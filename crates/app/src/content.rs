//! Trang P3: ưu đãi (F06), kiểm tra giấy phép/lừa đảo (F18, bản đơn giản), hướng dẫn eKYC (F09).

use crate::auth::Viewer;
use crate::db;
use crate::error::{AppError, AppResult};
use crate::fmt;
use crate::state::AppState;
use crate::views::{message, opts, render, Nav, Opt};
use crate::web::{pay_in_label, payout_label};
use askama::Template;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use axum_extra::extract::Form;
use chrono::{DateTime, Utc};
use pulldown_cmark::{html, Event, Options, Parser};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::FromRow;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/uu-dai", get(promos))
        .route("/uu-dai/{id}/phan-hoi", post(promo_feedback))
        .route("/kiem-tra", get(check))
        .route("/huong-dan", get(guides))
        .route("/huong-dan/{slug}", get(guide))
        .route("/admin/guides", get(admin_guides).post(admin_save_guide))
        .route(
            "/admin/licensed",
            get(admin_licensed).post(admin_add_licensed),
        )
}

fn done(r: AppResult<Response>) -> Response {
    r.unwrap_or_else(IntoResponse::into_response)
}

/// Bỏ dấu tiếng Việt, chữ thường, chỉ giữ chữ, số và khoảng trắng (dùng cho so khớp tên).
pub fn normalize_name(s: &str) -> String {
    const GROUPS: &[(&str, char)] = &[
        ("àáạảãâầấậẩẫăằắặẳẵ", 'a'),
        ("èéẹẻẽêềếệểễ", 'e'),
        ("ìíịỉĩ", 'i'),
        ("òóọỏõôồốộổỗơờớợởỡ", 'o'),
        ("ùúụủũưừứựửữ", 'u'),
        ("ỳýỵỷỹ", 'y'),
        ("đ", 'd'),
    ];
    let lowered = s.to_lowercase();
    let mut out = String::with_capacity(lowered.len());
    for c in lowered.chars() {
        let c = GROUPS
            .iter()
            .find(|(g, _)| g.contains(c))
            .map(|(_, b)| *b)
            .unwrap_or(c);
        if c.is_alphanumeric() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    // Bỏ các từ chỉ loại hình công ty để so khớp phần tên chính.
    out.split_whitespace()
        .filter(|w| {
            !matches!(
                *w,
                "co" | "ltd"
                    | "inc"
                    | "kk"
                    | "k"
                    | "corp"
                    | "corporation"
                    | "company"
                    | "cong"
                    | "ty"
                    | "tnhh"
                    | "jsc"
                    | "the"
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ---------------------------------------------------------------------------
// Ưu đãi
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct PromoRow {
    id: Uuid,
    provider: String,
    provider_slug: String,
    pay_in: String,
    payout: String,
    title: String,
    kind: String,
    value: Decimal,
    code: Option<String>,
    new_customer_only: bool,
    ends_at: DateTime<Utc>,
    terms: String,
    source_url: String,
    status: String,
    origin: String,
}

struct PromoView {
    id: Uuid,
    provider: String,
    provider_slug: String,
    method: String,
    title: String,
    benefit: String,
    code: String,
    new_customer_only: bool,
    ends: String,
    terms: String,
    source_url: String,
    under_review: bool,
}

#[derive(Template)]
#[template(path = "promos.html")]
struct PromosPage {
    nav: Nav,
    rows: Vec<PromoView>,
    filter_new: bool,
    thanks: bool,
}

#[derive(Deserialize)]
struct PromoQuery {
    moi: Option<String>,
    cam_on: Option<String>,
}

fn benefit(kind: &str, value: Decimal) -> String {
    match kind {
        "FEE_WAIVER" if value.is_zero() => "Miễn toàn bộ phí chuyển".into(),
        "FEE_WAIVER" => format!("Giảm {} phí", fmt::decimal_vi(value, 0)),
        "RATE_BOOST_ABS" => format!("Cộng thêm {} đ vào tỷ giá", fmt::decimal_vi(value, 2)),
        "RATE_BOOST_PCT" => format!("Tỷ giá tốt hơn {}", fmt::pct(value * Decimal::ONE_HUNDRED)),
        "FIXED_BONUS_VND" => format!("Người nhận được cộng thêm {}", fmt::vnd(value)),
        "CASHBACK" => format!("Hoàn tiền {} sau giao dịch", fmt::decimal_vi(value, 0)),
        _ => String::new(),
    }
}

async fn promos(State(st): State<AppState>, v: Viewer, Query(q): Query<PromoQuery>) -> Response {
    let filter_new = q.moi.is_some();
    done(async {
        let rows = sqlx::query_as::<_, PromoRow>(
            "select pr.id, pv.name as provider, pv.slug as provider_slug, p.pay_in, p.payout, pr.title, pr.kind, pr.value, pr.code,
                    pr.new_customer_only, pr.ends_at, pr.terms, pr.source_url, pr.status, pr.origin
             from promos pr join products p on p.id = pr.product_id join providers pv on pv.id = p.provider_id
             where pr.status in ('ACTIVE', 'UNDER_REVIEW') and pr.starts_at <= now() and pr.ends_at > now()
               and pv.status = 'ACTIVE' and p.status = 'ACTIVE'
               and exists (select 1 from licenses l where l.provider_id = pv.id and l.status = 'VERIFIED')
               and ($1 = false or pr.new_customer_only)
             order by pr.ends_at",
        )
        .bind(filter_new)
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|r| PromoView {
            id: r.id,
            provider: r.provider,
            provider_slug: r.provider_slug,
            method: format!("{} → {}", db::parse_enum(&r.pay_in).map(pay_in_label).unwrap_or("?"), db::parse_enum(&r.payout).map(payout_label).unwrap_or("?")),
            title: r.title,
            benefit: benefit(&r.kind, r.value),
            code: r.code.unwrap_or_default(),
            new_customer_only: r.new_customer_only,
            ends: if r.origin == "AUTO" {
                "Đang có trên trang của hãng".into()
            } else {
                format!("Hết hạn {}", fmt::when(r.ends_at, eta::VN_TZ))
            },
            terms: r.terms,
            source_url: r.source_url,
            under_review: r.status == "UNDER_REVIEW",
        })
        .collect();
        Ok(render(&PromosPage { nav: v.nav(&st, "promos"), rows, filter_new, thanks: q.cam_on.is_some() }))
    }
    .await)
}

#[derive(Deserialize)]
struct FeedbackForm {
    csrf: String,
    works: String,
}

/// FR-PRM-003: ≥ 3 phản hồi "không dùng được" trong 24 giờ → `UNDER_REVIEW`.
async fn promo_feedback(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<FeedbackForm>,
) -> Response {
    done(async {
        v.check_csrf(&f.csrf)?;
        sqlx::query("insert into promo_feedback (promo_id, works) values ($1, $2)").bind(id).bind(f.works == "yes").execute(&st.pool).await?;
        sqlx::query(
            "update promos set status = 'UNDER_REVIEW' where id = $1 and status = 'ACTIVE'
             and (select count(*) from promo_feedback where promo_id = $1 and not works and created_at > now() - interval '24 hours') >= 3",
        )
        .bind(id)
        .execute(&st.pool)
        .await?;
        Ok(Redirect::to("/uu-dai?cam_on=1").into_response())
    }
    .await)
}

// ---------------------------------------------------------------------------
// Kiểm tra giấy phép / cảnh báo lừa đảo (F18, bản đơn giản)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputKind {
    Url,
    Phone,
    BankAccount,
    OrgName,
}

pub fn detect(q: &str) -> InputKind {
    let t = q.trim();
    let digits: String = t.chars().filter(char::is_ascii_digit).collect();
    let only_digits = t
        .chars()
        .all(|c| c.is_ascii_digit() || c == ' ' || c == '-' || c == '+' || c == '.');
    if t.contains("://")
        || t.starts_with("www.")
        || t.contains("facebook.com")
        || t.contains("fb.com")
        || (t.contains('.') && !t.contains(' ') && t.chars().any(char::is_alphabetic))
    {
        InputKind::Url
    } else if only_digits
        && (t.starts_with('+') || t.starts_with('0'))
        && (9..=12).contains(&digits.len())
    {
        InputKind::Phone
    } else if only_digits && digits.len() >= 6 {
        InputKind::BankAccount
    } else {
        InputKind::OrgName
    }
}

struct Match {
    name: String,
    regulator: String,
    license_no: String,
    source_url: String,
    profile: Option<String>,
    similarity: String,
}

#[derive(Template)]
#[template(path = "check.html")]
struct CheckPage {
    nav: Nav,
    q: String,
    searched: bool,
    kind_label: &'static str,
    licensed: bool,
    matches: Vec<Match>,
    personal_transfer: bool,
}

async fn check(
    State(st): State<AppState>,
    v: Viewer,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let query: String = q
        .get("q")
        .map(|s| s.trim().chars().take(300).collect())
        .unwrap_or_default();
    if query.chars().count() < 3 {
        return render(&CheckPage {
            nav: v.nav(&st, "check"),
            q: query.clone(),
            searched: !query.is_empty(),
            kind_label: "",
            licensed: false,
            matches: vec![],
            personal_transfer: false,
        });
    }
    let kind = detect(&query);
    done(async {
        let mut matches = Vec::new();
        if kind == InputKind::OrgName || kind == InputKind::Url {
            let needle = match kind {
                InputKind::Url => {
                    let host = query.split("://").last().unwrap_or(&query).trim_start_matches("www.");
                    host.split(['/', '.']).next().unwrap_or(host).to_string()
                }
                _ => query.clone(),
            };
            let norm = normalize_name(&needle);
            // Nhà cung cấp trong danh mục có giấy phép kiểm chứng.
            let rows: Vec<(String, String, String, String, String, f32)> = sqlx::query_as(
                "select pv.name, l.regulator, l.license_no, l.source_url, pv.slug,
                        greatest(similarity(lower(pv.name), $1), similarity(lower(pv.legal_name), $1), similarity(lower(pv.website_url), $1)) as sim
                 from providers pv join licenses l on l.provider_id = pv.id and l.status = 'VERIFIED'
                 where greatest(similarity(lower(pv.name), $1), similarity(lower(pv.legal_name), $1), similarity(lower(pv.website_url), $1)) > 0.35
                 order by sim desc limit 5",
            )
            .bind(&norm)
            .fetch_all(&st.pool)
            .await?;
            for (name, regulator, license_no, source_url, slug, sim) in rows {
                matches.push(Match { name, regulator, license_no, source_url, profile: Some(format!("/nha-cung-cap/{slug}")), similarity: format!("{}%", sim_pct(sim)) });
            }
            // Danh sách tổ chức được cấp phép nhập từ cơ quan quản lý.
            let rows: Vec<(String, String, String, String, f32)> = sqlx::query_as(
                "select name, regulator, license_no, source_url, similarity(name_normalized, $1) as sim
                 from licensed_entities where similarity(name_normalized, $1) > 0.35 order by sim desc limit 5",
            )
            .bind(&norm)
            .fetch_all(&st.pool)
            .await?;
            for (name, regulator, license_no, source_url, sim) in rows {
                if !matches.iter().any(|m| m.name == name) {
                    matches.push(Match { name, regulator, license_no, source_url, profile: None, similarity: format!("{}%", sim_pct(sim)) });
                }
            }
        }
        let kind_label = match kind {
            InputKind::Url => "Website / trang mạng xã hội",
            InputKind::Phone => "Số điện thoại",
            InputKind::BankAccount => "Số tài khoản",
            InputKind::OrgName => "Tên tổ chức",
        };
        Ok(render(&CheckPage {
            nav: v.nav(&st, "check"),
            q: query.clone(),
            searched: true,
            kind_label,
            licensed: !matches.is_empty(),
            matches,
            personal_transfer: matches!(kind, InputKind::Phone | InputKind::BankAccount),
        }))
    }
    .await)
}

/// Quy đổi độ tương đồng pg_trgm (0–1) sang phần trăm để hiển thị.
fn sim_pct(sim: f32) -> u32 {
    let scaled = Decimal::from_f32_retain(sim).unwrap_or_default() * Decimal::ONE_HUNDRED;
    u32::try_from(scaled.round().mantissa()).unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Hướng dẫn eKYC (F09)
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct GuideRow {
    id: Uuid,
    slug: String,
    title: String,
    summary: String,
    country: String,
    body_md: String,
    reviewed_at: DateTime<Utc>,
    status: String,
    provider_id: Option<Uuid>,
    provider: Option<String>,
}

struct GuideCard {
    slug: String,
    title: String,
    summary: String,
    country: String,
    provider: String,
    reviewed: String,
    outdated: bool,
}

#[derive(Template)]
#[template(path = "guides.html")]
struct GuidesPage {
    nav: Nav,
    rows: Vec<GuideCard>,
}

const GUIDE_SELECT: &str = "select g.id, g.slug, g.title, g.summary, g.country, g.body_md, g.reviewed_at, g.status, g.provider_id, pv.name as provider
                            from guides g left join providers pv on pv.id = g.provider_id";

fn country_label(c: &str) -> &'static str {
    match c {
        "JP" => "Nhật Bản",
        "KR" => "Hàn Quốc",
        "TW" => "Đài Loan",
        "VN" => "Việt Nam",
        _ => "Khác",
    }
}

fn to_card(g: GuideRow) -> GuideCard {
    GuideCard {
        outdated: Utc::now() - g.reviewed_at > chrono::Duration::days(180), // FR-GUI-002
        reviewed: g
            .reviewed_at
            .with_timezone(&eta::VN_TZ)
            .format("%d/%m/%Y")
            .to_string(),
        slug: g.slug,
        title: g.title,
        summary: g.summary,
        country: country_label(&g.country).to_string(),
        provider: g.provider.unwrap_or_default(),
    }
}

async fn guides(State(st): State<AppState>, v: Viewer) -> Response {
    done(
        async {
            let rows = sqlx::query_as::<_, GuideRow>(&format!(
                "{GUIDE_SELECT} where g.status = 'PUBLISHED' order by g.country, g.title"
            ))
            .fetch_all(&st.pool)
            .await?
            .into_iter()
            .map(to_card)
            .collect();
            Ok(render(&GuidesPage {
                nav: v.nav(&st, "guides"),
                rows,
            }))
        }
        .await,
    )
}

/// Markdown → HTML; HTML thô trong nội dung bị chuyển thành chữ để tránh chèn mã.
pub fn markdown(md: &str) -> String {
    let parser = Parser::new_ext(md, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH).map(
        |e| match e {
            Event::Html(s) | Event::InlineHtml(s) => Event::Text(s),
            other => other,
        },
    );
    let mut out = String::new();
    html::push_html(&mut out, parser);
    out
}

#[derive(Template)]
#[template(path = "guide.html")]
struct GuidePage {
    nav: Nav,
    g: GuideCard,
    body_html: String,
}

async fn guide(State(st): State<AppState>, v: Viewer, Path(slug): Path<String>) -> Response {
    let row = sqlx::query_as::<_, GuideRow>(&format!(
        "{GUIDE_SELECT} where g.slug = $1 and g.status = 'PUBLISHED'"
    ))
    .bind(&slug)
    .fetch_optional(&st.pool)
    .await;
    match row {
        Ok(Some(g)) => {
            let body_html = markdown(&g.body_md);
            render(&GuidePage {
                nav: v.nav(&st, "guides"),
                g: to_card(g),
                body_html,
            })
        }
        Ok(None) => message(
            v.nav(&st, "guides"),
            StatusCode::NOT_FOUND,
            "Không tìm thấy",
            "Không có hướng dẫn này.",
            "/huong-dan",
        ),
        Err(e) => AppError::from(e).into_response(),
    }
}

// ---------------------------------------------------------------------------
// Quản trị: hướng dẫn & danh sách tổ chức được cấp phép
// ---------------------------------------------------------------------------

struct GuideEdit {
    id: String,
    slug: String,
    title: String,
    summary: String,
    body_md: String,
    countries: Vec<Opt>,
    providers: Vec<Opt>,
    statuses: Vec<Opt>,
}

#[derive(Template)]
#[template(path = "admin/guides.html")]
struct AdminGuidesPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<(String, String, String, String)>,
    edit: GuideEdit,
    message: Option<String>,
}

#[derive(Deserialize)]
struct EditQuery {
    edit: Option<Uuid>,
}

const COUNTRIES: &[(&str, &str)] = &[
    ("JP", "Nhật Bản"),
    ("KR", "Hàn Quốc"),
    ("TW", "Đài Loan"),
    ("VN", "Việt Nam"),
];
const GUIDE_STATUSES: &[(&str, &str)] = &[("PUBLISHED", "Xuất bản"), ("DRAFT", "Bản nháp")];

async fn admin_guides_page(
    st: &AppState,
    v: &Viewer,
    edit_id: Option<Uuid>,
    message: Option<String>,
) -> AppResult<Response> {
    let all = sqlx::query_as::<_, GuideRow>(&format!("{GUIDE_SELECT} order by g.reviewed_at desc"))
        .fetch_all(&st.pool)
        .await?;
    let current = edit_id.and_then(|id| all.iter().find(|g| g.id == id));
    let provider_rows: Vec<(Uuid, String)> =
        sqlx::query_as("select id, name from providers order by name")
            .fetch_all(&st.pool)
            .await?;
    let sel_provider = current
        .and_then(|g| g.provider_id)
        .map(|u| u.to_string())
        .unwrap_or_default();
    let mut providers = vec![Opt {
        value: String::new(),
        label: "Chung cho mọi nhà cung cấp".into(),
        selected: sel_provider.is_empty(),
    }];
    providers.extend(provider_rows.into_iter().map(|(id, name)| Opt {
        selected: id.to_string() == sel_provider,
        value: id.to_string(),
        label: name,
    }));
    let edit = GuideEdit {
        id: current.map(|g| g.id.to_string()).unwrap_or_default(),
        slug: current.map(|g| g.slug.clone()).unwrap_or_default(),
        title: current.map(|g| g.title.clone()).unwrap_or_default(),
        summary: current.map(|g| g.summary.clone()).unwrap_or_default(),
        body_md: current.map(|g| g.body_md.clone()).unwrap_or_default(),
        countries: opts(
            COUNTRIES,
            current.map(|g| g.country.as_str()).unwrap_or("JP"),
        ),
        providers,
        statuses: opts(
            GUIDE_STATUSES,
            current.map(|g| g.status.as_str()).unwrap_or("PUBLISHED"),
        ),
    };
    let rows = all
        .iter()
        .map(|g| {
            (
                g.id.to_string(),
                g.title.clone(),
                g.slug.clone(),
                g.status.clone(),
            )
        })
        .collect();
    Ok(render(&AdminGuidesPage {
        nav: v.nav(st, "admin"),
        section: "guides",
        rows,
        edit,
        message,
    }))
}

async fn admin_guides(
    State(st): State<AppState>,
    v: Viewer,
    Query(q): Query<EditQuery>,
) -> Response {
    if let Err(r) = v.require_staff("/admin/guides") {
        return r;
    }
    done(admin_guides_page(&st, &v, q.edit, None).await)
}

#[derive(Deserialize)]
struct GuideForm {
    csrf: String,
    #[serde(default)]
    id: String,
    slug: String,
    title: String,
    #[serde(default)]
    summary: String,
    country: String,
    #[serde(default)]
    provider_id: String,
    body_md: String,
    status: String,
}

async fn admin_save_guide(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<GuideForm>,
) -> Response {
    let u = match v.require_staff("/admin/guides") {
        Ok(u) => u.clone(),
        Err(r) => return r,
    };
    let res = async {
        v.check_csrf(&f.csrf)?;
        let slug = f.slug.trim().to_lowercase();
        if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') || f.title.trim().is_empty() || f.body_md.trim().is_empty() {
            return Err(AppError::field("slug", "FORMAT", "Cần slug (chữ thường, số, gạch ngang), tiêu đề và nội dung."));
        }
        let country = COUNTRIES.iter().find(|(k, _)| *k == f.country).map(|(k, _)| *k).unwrap_or("JP");
        let status = if f.status == "DRAFT" { "DRAFT" } else { "PUBLISHED" };
        let provider = Uuid::parse_str(&f.provider_id).ok();
        let id = match Uuid::parse_str(&f.id) {
            Ok(id) => {
                sqlx::query("update guides set slug = $2, title = $3, summary = $4, country = $5, provider_id = $6, body_md = $7, status = $8, reviewed_at = now() where id = $1")
                    .bind(id)
                    .bind(&slug)
                    .bind(f.title.trim())
                    .bind(f.summary.trim())
                    .bind(country)
                    .bind(provider)
                    .bind(&f.body_md)
                    .bind(status)
                    .execute(&st.pool)
                    .await?;
                id
            }
            Err(_) => {
                let (id,): (Uuid,) = sqlx::query_as("insert into guides (slug, title, summary, country, provider_id, body_md, status) values ($1, $2, $3, $4, $5, $6, $7) returning id")
                    .bind(&slug)
                    .bind(f.title.trim())
                    .bind(f.summary.trim())
                    .bind(country)
                    .bind(provider)
                    .bind(&f.body_md)
                    .bind(status)
                    .fetch_one(&st.pool)
                    .await?;
                id
            }
        };
        sqlx::query("insert into audit_logs (actor, action, entity, entity_id, after) values ($1, 'save', 'guide', $2, $3)")
            .bind(&u.email)
            .bind(id.to_string())
            .bind(sqlx::types::Json(serde_json::json!({ "slug": slug, "status": status })))
            .execute(&st.pool)
            .await?;
        Ok::<_, AppError>(Redirect::to(&format!("/admin/guides?edit={id}")).into_response())
    }
    .await;
    match res {
        Ok(r) => r,
        Err(e @ AppError::Validation(_)) => done(
            admin_guides_page(&st, &v, Uuid::parse_str(&f.id).ok(), Some(e.user_message())).await,
        ),
        Err(AppError::Internal(e)) if e.to_string().contains("unique") => {
            done(admin_guides_page(&st, &v, None, Some("Slug đã tồn tại.".into())).await)
        }
        Err(e) => e.into_response(),
    }
}

#[derive(Template)]
#[template(path = "admin/licensed.html")]
struct AdminLicensedPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<(String, String, String, String)>,
    message: Option<String>,
}

async fn admin_licensed_page(
    st: &AppState,
    v: &Viewer,
    message: Option<String>,
) -> AppResult<Response> {
    let rows: Vec<(String, String, String, String)> =
        sqlx::query_as("select name, country, regulator, license_no from licensed_entities order by country, name limit 1000").fetch_all(&st.pool).await?;
    Ok(render(&AdminLicensedPage {
        nav: v.nav(st, "admin"),
        section: "licensed",
        rows,
        message,
    }))
}

async fn admin_licensed(State(st): State<AppState>, v: Viewer) -> Response {
    if let Err(r) = v.require_staff("/admin/licensed") {
        return r;
    }
    done(admin_licensed_page(&st, &v, None).await)
}

#[derive(Deserialize)]
struct LicensedForm {
    csrf: String,
    /// Mỗi dòng: `Tên tổ chức,JP,Cơ quan cấp,Số đăng ký,URL nguồn`
    csv: String,
}

async fn admin_add_licensed(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<LicensedForm>,
) -> Response {
    if let Err(r) = v.require_staff("/admin/licensed") {
        return r;
    }
    done(async {
        v.check_csrf(&f.csrf)?;
        let (mut ok, mut bad) = (0, Vec::new());
        for (i, line) in f.csv.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let p: Vec<&str> = line.split(',').map(str::trim).collect();
            if p.len() < 3 || p[0].is_empty() || p[1].len() != 2 {
                bad.push(i + 1);
                continue;
            }
            sqlx::query("insert into licensed_entities (name, name_normalized, country, regulator, license_no, source_url) values ($1, $2, upper($3), $4, $5, $6)")
                .bind(p[0])
                .bind(normalize_name(p[0]))
                .bind(p[1])
                .bind(p[2])
                .bind(p.get(3).copied().unwrap_or(""))
                .bind(p.get(4).copied().unwrap_or(""))
                .execute(&st.pool)
                .await?;
            ok += 1;
        }
        let msg = if bad.is_empty() { format!("Đã thêm {ok} tổ chức.") } else { format!("Đã thêm {ok} tổ chức; bỏ qua dòng {bad:?}.") };
        admin_licensed_page(&st, &v, Some(msg)).await
    }
    .await)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_input_kinds() {
        assert_eq!(detect("https://facebook.com/doiyengiacao"), InputKind::Url);
        assert_eq!(detect("090 123 4567"), InputKind::Phone);
        assert_eq!(detect("+81 80 1234 5678"), InputKind::Phone);
        assert_eq!(detect("19036789012345"), InputKind::BankAccount);
        assert_eq!(detect("Đổi Yên Giá Cao Uy Tín"), InputKind::OrgName);
    }

    #[test]
    fn normalizes_vietnamese_names() {
        assert_eq!(
            normalize_name("Công ty TNHH Đổi Tiền Nhanh"),
            "doi tien nhanh"
        );
        assert_eq!(
            normalize_name("Demo B Remittance K.K."),
            "demo b remittance"
        );
    }

    #[test]
    fn markdown_escapes_raw_html() {
        let out = markdown("# Tiêu đề\n\n<script>alert(1)</script>\n\n**đậm**");
        assert!(out.contains("<h1>Tiêu đề</h1>"));
        assert!(!out.contains("<script>"));
        assert!(out.contains("<strong>đậm</strong>"));
    }
}
