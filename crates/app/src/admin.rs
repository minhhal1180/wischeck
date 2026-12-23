//! Trang quản trị `/admin` (UC-08, FR-ADM-001…006, FR-LIC, FR-PRM, BR-19).
//! Chỉ dành cho vai trò `DATA_OPS` và `ADMIN`. Mọi thao tác ghi đều kiểm tra CSRF và ghi `audit_logs`.

use crate::auth::{User, Viewer};
use crate::db::{self, parse_enum};
use crate::error::{AppError, AppResult};
use crate::fmt;
use crate::state::AppState;
use crate::views::{opts, render, Nav, Opt};
use crate::web::{pay_in_label, payout_label};
use askama::Template;
use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use axum_extra::extract::Form;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain::{FeeTier, PayInMethod, PayoutMethod};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::types::Json;
use sqlx::FromRow;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/admin", get(dashboard))
        .route("/admin/providers", get(providers).post(create_provider))
        .route("/admin/providers/{id}", get(provider).post(update_provider))
        .route("/admin/providers/{id}/licenses", post(add_license))
        .route("/admin/licenses/{id}", post(update_license))
        .route("/admin/products/new", get(new_product))
        .route("/admin/products", post(create_product))
        .route("/admin/products/{id}", get(product).post(update_product))
        .route("/admin/products/{id}/fees", post(add_fee_schedule))
        .route("/admin/products/{id}/rates", post(add_rate))
        .route("/admin/rates/{id}/approve", post(approve_rate))
        .route("/admin/rates/{id}/reject", post(reject_rate))
        .route("/admin/holidays", get(holidays).post(add_holidays))
        .route("/admin/holidays/delete", post(delete_holiday))
        .route("/admin/promos", get(promos).post(create_promo))
        .route("/admin/promos/{id}", post(update_promo))
        .route("/admin/reports", get(reports))
        .route("/admin/reports/{id}", post(resolve_report))
        .route("/admin/users", get(users))
        .route("/admin/users/{id}", post(update_user))
        .route("/admin/audit", get(audit_page))
        .route("/admin/demo", post(demo))
}

macro_rules! staff {
    ($v:expr, $next:expr) => {
        match $v.require_staff($next) {
            Ok(u) => u.clone(),
            Err(r) => return r,
        }
    };
}

fn done(r: AppResult<Response>) -> Response {
    r.unwrap_or_else(IntoResponse::into_response)
}

// ---------------------------------------------------------------------------
// Tiện ích
// ---------------------------------------------------------------------------

/// Đọc số thập phân từ form quản trị: chấp nhận `171.30`, `171,30`, `1 000`.
pub fn dec_field(name: &str, s: &str) -> AppResult<Decimal> {
    let t: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let t = if t.contains(',') && !t.contains('.') {
        t.replace(',', ".")
    } else {
        t.replace(',', "")
    };
    t.parse::<Decimal>()
        .map_err(|_| AppError::field(name, "FORMAT", &format!("{name}: số không hợp lệ")))
}

pub fn dec_opt(name: &str, s: &str) -> AppResult<Option<Decimal>> {
    if s.trim().is_empty() {
        Ok(None)
    } else {
        dec_field(name, s).map(Some)
    }
}

fn time_field(name: &str, s: &str) -> AppResult<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M")
        .map_err(|_| AppError::field(name, "FORMAT", &format!("{name}: giờ phải có dạng HH:MM")))
}

async fn audit(
    st: &AppState,
    actor: &User,
    action: &str,
    entity: &str,
    id: &str,
    after: serde_json::Value,
) {
    if let Err(e) = sqlx::query("insert into audit_logs (actor, action, entity, entity_id, after) values ($1, $2, $3, $4, $5)")
        .bind(&actor.email)
        .bind(action)
        .bind(entity)
        .bind(id)
        .bind(Json(after))
        .execute(&st.pool)
        .await
    {
        tracing::warn!(error = %e, "không ghi được audit log");
    }
}

fn nav(v: &Viewer, st: &AppState) -> Nav {
    v.nav(st, "admin")
}

const PAY_IN: &[(&str, &str)] = &[
    ("BANK_TRANSFER", "Chuyển khoản"),
    ("DEBIT_CARD", "Thẻ ghi nợ"),
    ("CREDIT_CARD", "Thẻ tín dụng"),
    ("CONVENIENCE_STORE", "Cửa hàng tiện lợi"),
    ("ATM_CASH", "Tiền mặt tại ATM"),
    ("LOCAL_EWALLET", "Ví điện tử nước sở tại"),
];
const PAYOUT: &[(&str, &str)] = &[
    ("VN_BANK_ACCOUNT", "Tài khoản ngân hàng VN"),
    ("MOMO", "MoMo"),
    ("ZALOPAY", "ZaloPay"),
    ("OTHER_EWALLET", "Ví khác"),
    ("CASH_PICKUP", "Tiền mặt tại quầy"),
    ("HOME_DELIVERY", "Giao tận nhà"),
];
const FEE_MODES: &[(&str, &str)] = &[("DEDUCTED", "Trừ vào tiền gửi"), ("ON_TOP", "Cộng thêm")];
const ROUNDINGS: &[(&str, &str)] = &[
    ("FLOOR1", "Làm tròn xuống tới 1 đ"),
    ("FLOOR1000", "Làm tròn xuống tới 1.000 đ"),
    ("ROUND1000", "Làm tròn tới 1.000 đ"),
];
const STATUSES: &[(&str, &str)] = &[("ACTIVE", "Đang hoạt động"), ("INACTIVE", "Tạm ẩn")];
const LICENSE_STATUSES: &[(&str, &str)] = &[
    ("VERIFIED", "Đã kiểm chứng"),
    ("PENDING", "Chờ kiểm chứng"),
    ("REVOKED", "Bị thu hồi"),
    ("EXPIRED", "Hết hạn"),
];
const PROMO_KINDS: &[(&str, &str)] = &[
    ("FEE_WAIVER", "Giảm/miễn phí (giá trị 0 = miễn toàn bộ)"),
    ("RATE_BOOST_ABS", "Cộng tỷ giá (đ/đơn vị)"),
    ("RATE_BOOST_PCT", "Cộng tỷ giá (%: 0.005 = 0,5%)"),
    ("FIXED_BONUS_VND", "Thưởng thêm VND"),
    ("CASHBACK", "Hoàn tiền (không cộng vào thực nhận)"),
];

fn method_line(pay_in: &str, payout: &str) -> String {
    format!(
        "{} → {}",
        parse_enum::<PayInMethod>(pay_in)
            .map(pay_in_label)
            .unwrap_or("?"),
        parse_enum::<PayoutMethod>(payout)
            .map(payout_label)
            .unwrap_or("?")
    )
}

// ---------------------------------------------------------------------------
// Tổng quan
// ---------------------------------------------------------------------------

struct FreshRow {
    product_id: Uuid,
    provider: String,
    method: String,
    rate: String,
    source: String,
    age: String,
    stale: bool,
}

struct QuarRow {
    id: i64,
    product_id: Uuid,
    provider: String,
    method: String,
    rate: String,
    deviation: String,
    created_by: String,
    can_approve: bool,
}

#[derive(Template)]
#[template(path = "admin/dashboard.html")]
struct Dashboard {
    nav: Nav,
    section: &'static str,
    stats: Vec<(String, String)>,
    mid_line: String,
    fresh: Vec<FreshRow>,
    quarantined: Vec<QuarRow>,
}

#[derive(FromRow)]
struct FreshDb {
    product_id: Uuid,
    provider: String,
    pay_in: String,
    payout: String,
    rate: Option<Decimal>,
    source: Option<String>,
    captured_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct QuarDb {
    id: i64,
    product_id: Uuid,
    provider: String,
    pay_in: String,
    payout: String,
    rate: Decimal,
    created_by: Option<Uuid>,
    creator: Option<String>,
}

async fn dashboard(State(st): State<AppState>, v: Viewer) -> Response {
    let u = staff!(v, "/admin");
    done(async {
        let count = |sql: &'static str| {
            let pool = st.pool.clone();
            async move { sqlx::query_as::<_, (i64,)>(sql).fetch_one(&pool).await.map(|r| r.0) }
        };
        let now = Utc::now();
        let stats = vec![
            ("Nhà cung cấp".to_string(), count("select count(*) from providers where status = 'ACTIVE'").await?.to_string()),
            ("Sản phẩm".to_string(), count("select count(*) from products where status = 'ACTIVE'").await?.to_string()),
            ("Lượt so sánh 24 giờ".to_string(), count("select count(*) from comparisons where created_at > now() - interval '1 day'").await?.to_string()),
            ("Click-out 24 giờ".to_string(), count("select count(*) from click_outs where created_at > now() - interval '1 day'").await?.to_string()),
            ("Báo sai giá đang mở".to_string(), count("select count(*) from price_reports where status = 'OPEN'").await?.to_string()),
            ("Người dùng".to_string(), count("select count(*) from users").await?.to_string()),
            ("Cảnh báo đang bật".to_string(), count("select count(*) from alerts where status = 'ACTIVE'").await?.to_string()),
        ];
        let mid = db::latest_mid(&st.pool, "JPY-VND").await?;
        let mid_line = match &mid {
            Some(m) => format!("JPY-VND = {} · {} · {}", fmt::rate(m.rate), m.source, fmt::ago(m.captured_at, now)),
            None => "Chưa có tỷ giá thị trường".into(),
        };
        let fresh_rows = sqlx::query_as::<_, FreshDb>(
            "select p.id as product_id, pv.name as provider, p.pay_in, p.payout, r.rate, r.source, r.captured_at
             from products p join providers pv on pv.id = p.provider_id
             left join lateral (select rate, source, captured_at from provider_rates x
                                where x.product_id = p.id and x.status = 'PUBLISHED' order by captured_at desc limit 1) r on true
             where p.status = 'ACTIVE' order by r.captured_at nulls first, pv.name",
        )
        .fetch_all(&st.pool)
        .await?;
        let fresh = fresh_rows
            .into_iter()
            .map(|r| {
                let stale = r.captured_at.is_none_or(|t| now - t > chrono::Duration::hours(st.config.manual_stale_hours));
                FreshRow {
                    product_id: r.product_id,
                    provider: r.provider,
                    method: method_line(&r.pay_in, &r.payout),
                    rate: r.rate.map(fmt::rate).unwrap_or_else(|| "—".into()),
                    source: r.source.unwrap_or_default(),
                    age: r.captured_at.map(|t| fmt::ago(t, now)).unwrap_or_else(|| "chưa có".into()),
                    stale,
                }
            })
            .collect();
        let mid_rate = mid.map(|m| m.rate);
        let quarantined = sqlx::query_as::<_, QuarDb>(
            "select r.id, r.product_id, pv.name as provider, p.pay_in, p.payout, r.rate, r.created_by, u.email as creator
             from provider_rates r join products p on p.id = r.product_id join providers pv on pv.id = p.provider_id
             left join users u on u.id = r.created_by
             where r.status = 'QUARANTINED' order by r.captured_at desc",
        )
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|r| QuarRow {
            id: r.id,
            product_id: r.product_id,
            provider: r.provider,
            method: method_line(&r.pay_in, &r.payout),
            rate: fmt::rate(r.rate),
            deviation: mid_rate.map(|m| fmt::pct((r.rate - m) / m * Decimal::ONE_HUNDRED)).unwrap_or_else(|| "—".into()),
            created_by: r.creator.unwrap_or_else(|| "hệ thống".into()),
            can_approve: r.created_by != Some(u.id),
        })
        .collect();
        Ok(render(&Dashboard { nav: nav(&v, &st), section: "dashboard", stats, mid_line, fresh, quarantined }))
    }
    .await)
}

// ---------------------------------------------------------------------------
// Nhà cung cấp & giấy phép
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct ProviderListRow {
    id: Uuid,
    slug: String,
    name: String,
    status: String,
    products: i64,
    licensed: bool,
}

#[derive(Template)]
#[template(path = "admin/providers.html")]
struct ProvidersPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<ProviderListRow>,
    error: Option<String>,
}

async fn providers_page(st: &AppState, v: &Viewer, error: Option<String>) -> AppResult<Response> {
    let rows = sqlx::query_as::<_, ProviderListRow>(
        "select pv.id, pv.slug, pv.name, pv.status,
                (select count(*) from products p where p.provider_id = pv.id) as products,
                exists (select 1 from licenses l where l.provider_id = pv.id and l.status = 'VERIFIED') as licensed
         from providers pv order by pv.name",
    )
    .fetch_all(&st.pool)
    .await?;
    Ok(render(&ProvidersPage {
        nav: nav(v, st),
        section: "providers",
        rows,
        error,
    }))
}

async fn providers(State(st): State<AppState>, v: Viewer) -> Response {
    let _u = staff!(v, "/admin/providers");
    done(providers_page(&st, &v, None).await)
}

#[derive(Deserialize)]
struct ProviderForm {
    csrf: String,
    #[serde(default)]
    slug: String,
    name: String,
    #[serde(default)]
    legal_name: String,
    #[serde(default)]
    website_url: String,
    #[serde(default)]
    vi_support: String,
    #[serde(default)]
    status: String,
}

fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 60
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

async fn create_provider(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<ProviderForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    done(async {
        v.check_csrf(&f.csrf)?;
        let slug = f.slug.trim().to_lowercase();
        if !valid_slug(&slug) || f.name.trim().is_empty() {
            return providers_page(&st, &v, Some("Slug chỉ gồm chữ thường, số, dấu gạch ngang; tên không được trống.".into())).await;
        }
        let id: Result<(Uuid,), _> = sqlx::query_as("insert into providers (slug, name, legal_name, website_url, vi_support) values ($1, $2, $3, $4, $5) returning id")
            .bind(&slug)
            .bind(f.name.trim())
            .bind(f.legal_name.trim())
            .bind(f.website_url.trim())
            .bind(f.vi_support.trim())
            .fetch_one(&st.pool)
            .await;
        match id {
            Ok((id,)) => {
                audit(&st, &u, "create", "provider", &id.to_string(), serde_json::json!({ "slug": slug, "name": f.name })).await;
                Ok(Redirect::to(&format!("/admin/providers/{id}")).into_response())
            }
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => providers_page(&st, &v, Some(format!("Slug \"{slug}\" đã tồn tại."))).await,
            Err(e) => Err(e.into()),
        }
    }
    .await)
}

#[derive(FromRow)]
struct ProviderEditRow {
    id: Uuid,
    slug: String,
    name: String,
    legal_name: String,
    website_url: String,
    vi_support: String,
    status: String,
}

#[derive(FromRow)]
struct LicenseAdminRow {
    id: Uuid,
    country: String,
    regulator: String,
    license_type: String,
    license_no: String,
    status: String,
    verified_at: Option<DateTime<Utc>>,
    source_url: String,
}

struct LicenseView {
    id: Uuid,
    country: String,
    regulator: String,
    license_type: String,
    license_no: String,
    verified_at: String,
    source_url: String,
    statuses: Vec<Opt>,
}

#[derive(FromRow)]
struct ProductListRow {
    id: Uuid,
    corridor_code: String,
    pay_in: String,
    payout: String,
    fee_mode: String,
    status: String,
}

struct ProductLink {
    id: Uuid,
    corridor: String,
    method: String,
    fee_mode: String,
    status: String,
}

#[derive(Template)]
#[template(path = "admin/provider.html")]
struct ProviderEditPage {
    nav: Nav,
    section: &'static str,
    p: ProviderEditRow,
    statuses: Vec<Opt>,
    licenses: Vec<LicenseView>,
    new_license_statuses: Vec<Opt>,
    products: Vec<ProductLink>,
    saved: bool,
}

#[derive(Deserialize)]
struct SavedQuery {
    saved: Option<String>,
}

async fn provider(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Query(q): Query<SavedQuery>,
) -> Response {
    let _u = staff!(v, "/admin/providers");
    done(async {
        let p = sqlx::query_as::<_, ProviderEditRow>("select id, slug, name, legal_name, website_url, vi_support, status from providers where id = $1")
            .bind(id)
            .fetch_optional(&st.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("nhà cung cấp".into()))?;
        let licenses = sqlx::query_as::<_, LicenseAdminRow>(
            "select id, country, regulator, license_type, license_no, status, verified_at, source_url from licenses where provider_id = $1 order by country",
        )
        .bind(id)
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|l| LicenseView {
            id: l.id,
            statuses: opts(LICENSE_STATUSES, &l.status),
            country: l.country,
            regulator: l.regulator,
            license_type: l.license_type,
            license_no: l.license_no,
            verified_at: l.verified_at.map(|t| fmt::when(t, eta::VN_TZ)).unwrap_or_else(|| "—".into()),
            source_url: l.source_url,
        })
        .collect();
        let products = sqlx::query_as::<_, ProductListRow>("select id, corridor_code, pay_in, payout, fee_mode, status from products where provider_id = $1 order by corridor_code, pay_in")
            .bind(id)
            .fetch_all(&st.pool)
            .await?
            .into_iter()
            .map(|r| ProductLink {
                id: r.id,
                corridor: r.corridor_code,
                method: method_line(&r.pay_in, &r.payout),
                fee_mode: if r.fee_mode == "ON_TOP" { "Cộng thêm".into() } else { "Trừ vào tiền gửi".into() },
                status: r.status,
            })
            .collect();
        Ok(render(&ProviderEditPage {
            nav: nav(&v, &st),
            section: "providers",
            statuses: opts(STATUSES, &p.status),
            p,
            licenses,
            new_license_statuses: opts(LICENSE_STATUSES, "VERIFIED"),
            products,
            saved: q.saved.is_some(),
        }))
    }
    .await)
}

async fn update_provider(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<ProviderForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    done(async {
        v.check_csrf(&f.csrf)?;
        let status = if f.status == "INACTIVE" { "INACTIVE" } else { "ACTIVE" };
        sqlx::query("update providers set name = $2, legal_name = $3, website_url = $4, vi_support = $5, status = $6 where id = $1")
            .bind(id)
            .bind(f.name.trim())
            .bind(f.legal_name.trim())
            .bind(f.website_url.trim())
            .bind(f.vi_support.trim())
            .bind(status)
            .execute(&st.pool)
            .await?;
        audit(&st, &u, "update", "provider", &id.to_string(), serde_json::json!({ "name": f.name, "status": status })).await;
        Ok(Redirect::to(&format!("/admin/providers/{id}?saved=1")).into_response())
    }
    .await)
}

#[derive(Deserialize)]
struct LicenseForm {
    csrf: String,
    #[serde(default)]
    country: String,
    #[serde(default)]
    regulator: String,
    #[serde(default)]
    license_type: String,
    #[serde(default)]
    license_no: String,
    status: String,
    #[serde(default)]
    source_url: String,
}

fn license_status(s: &str) -> AppResult<&'static str> {
    LICENSE_STATUSES
        .iter()
        .find(|(k, _)| *k == s)
        .map(|(k, _)| *k)
        .ok_or_else(|| AppError::field("status", "ENUM", "Trạng thái giấy phép không hợp lệ."))
}

async fn add_license(
    State(st): State<AppState>,
    v: Viewer,
    Path(provider_id): Path<Uuid>,
    Form(f): Form<LicenseForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    done(async {
        v.check_csrf(&f.csrf)?;
        let status = license_status(&f.status)?;
        if f.country.trim().len() != 2 || f.regulator.trim().is_empty() || f.license_no.trim().is_empty() {
            return Err(AppError::field("license", "REQUIRED", "Cần mã quốc gia 2 ký tự, cơ quan cấp và số đăng ký."));
        }
        let (lid,): (Uuid,) = sqlx::query_as(
            "insert into licenses (provider_id, country, regulator, license_type, license_no, status, verified_at, source_url)
             values ($1, upper($2), $3, $4, $5, $6, case when $6 = 'VERIFIED' then now() end, $7) returning id",
        )
        .bind(provider_id)
        .bind(f.country.trim())
        .bind(f.regulator.trim())
        .bind(f.license_type.trim())
        .bind(f.license_no.trim())
        .bind(status)
        .bind(f.source_url.trim())
        .fetch_one(&st.pool)
        .await?;
        audit(&st, &u, "create", "license", &lid.to_string(), serde_json::json!({ "provider_id": provider_id, "status": status, "license_no": f.license_no })).await;
        Ok(Redirect::to(&format!("/admin/providers/{provider_id}?saved=1")).into_response())
    }
    .await)
}

async fn update_license(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<LicenseForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    done(async {
        v.check_csrf(&f.csrf)?;
        let status = license_status(&f.status)?;
        let (provider_id,): (Uuid,) = sqlx::query_as(
            "update licenses set status = $2, verified_at = case when $2 = 'VERIFIED' then now() else verified_at end where id = $1 returning provider_id",
        )
        .bind(id)
        .bind(status)
        .fetch_one(&st.pool)
        .await?;
        audit(&st, &u, "update_status", "license", &id.to_string(), serde_json::json!({ "status": status })).await;
        Ok(Redirect::to(&format!("/admin/providers/{provider_id}?saved=1")).into_response())
    }
    .await)
}

// ---------------------------------------------------------------------------
// Sản phẩm, biểu phí, tỷ giá
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct ProductEditRow {
    id: Uuid,
    provider_id: Uuid,
    provider_name: String,
    corridor_code: String,
    pay_in: String,
    payout: String,
    fee_mode: String,
    payout_fee_vnd: Decimal,
    limit_min: Decimal,
    limit_max: Option<Decimal>,
    vnd_rounding: String,
    schedule: Json<eta::ProductSchedule>,
    cash_payin_info: String,
    website_url: String,
    status: String,
    under_review: bool,
}

/// Giá trị form sản phẩm (đã định dạng sẵn để hiển thị).
struct ProductFormView {
    corridors: Vec<Opt>,
    pay_in: Vec<Opt>,
    payout: Vec<Opt>,
    fee_mode: Vec<Opt>,
    rounding: Vec<Opt>,
    status: Vec<Opt>,
    payout_fee_vnd: String,
    limit_min: String,
    limit_max: String,
    cutoff: String,
    processing_start: String,
    p50: String,
    p90: String,
    weekend_source: bool,
    weekend_payout: bool,
    payout_open: String,
    payout_close: String,
    cash_payin_info: String,
    website_url: String,
    under_review: bool,
}

struct FeeVersionView {
    version: i32,
    valid_from: String,
    tiers: String,
}

struct RateView {
    id: i64,
    captured_at: String,
    rate: String,
    min_amount: String,
    source: String,
    status: String,
    quarantined: bool,
}

#[derive(Template)]
#[template(path = "admin/product.html")]
struct ProductPage {
    nav: Nav,
    section: &'static str,
    product_id: Option<Uuid>,
    provider_id: Uuid,
    provider_name: String,
    form: ProductFormView,
    fees: Vec<FeeVersionView>,
    rates: Vec<RateView>,
    mid_line: String,
    saved: bool,
    message: Option<String>,
}

fn fmt_dec(d: Decimal) -> String {
    d.normalize().to_string()
}

/// Ô chọn hành lang: "Nhật Bản (JPY → VND)"…
pub(crate) async fn corridor_opts(st: &AppState, selected: &str) -> AppResult<Vec<Opt>> {
    Ok(db::corridors(&st.pool)
        .await?
        .into_iter()
        .map(|c| Opt {
            selected: c.code == selected,
            label: format!(
                "{} ({} → VND)",
                crate::web::country_vi(&c.source_country),
                c.source_currency
            ),
            value: c.code,
        })
        .collect())
}

fn default_schedule() -> eta::ProductSchedule {
    let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).expect("time");
    eta::ProductSchedule {
        source_tz: chrono_tz::Asia::Tokyo,
        cutoff_local: None,
        processing_start_local: t(9, 0),
        operates_weekend_source: true,
        operates_weekend_payout: true,
        payout_open_vn: t(8, 0),
        payout_close_vn: t(17, 0),
        processing_minutes_p50: 10,
        processing_minutes_p90: 30,
    }
}

fn form_view(p: Option<&ProductEditRow>, corridors: Vec<Opt>) -> ProductFormView {
    let s = p
        .map(|p| p.schedule.0.clone())
        .unwrap_or_else(default_schedule);
    let hm = |t: NaiveTime| t.format("%H:%M").to_string();
    ProductFormView {
        corridors,
        pay_in: opts(
            PAY_IN,
            p.map(|p| p.pay_in.as_str()).unwrap_or("BANK_TRANSFER"),
        ),
        payout: opts(
            PAYOUT,
            p.map(|p| p.payout.as_str()).unwrap_or("VN_BANK_ACCOUNT"),
        ),
        fee_mode: opts(
            FEE_MODES,
            p.map(|p| p.fee_mode.as_str()).unwrap_or("DEDUCTED"),
        ),
        rounding: opts(
            ROUNDINGS,
            p.map(|p| p.vnd_rounding.as_str()).unwrap_or("FLOOR1"),
        ),
        status: opts(STATUSES, p.map(|p| p.status.as_str()).unwrap_or("ACTIVE")),
        payout_fee_vnd: p
            .map(|p| fmt_dec(p.payout_fee_vnd))
            .unwrap_or_else(|| "0".into()),
        limit_min: p
            .map(|p| fmt_dec(p.limit_min))
            .unwrap_or_else(|| "1000".into()),
        limit_max: p.and_then(|p| p.limit_max).map(fmt_dec).unwrap_or_default(),
        cutoff: s.cutoff_local.map(hm).unwrap_or_default(),
        processing_start: hm(s.processing_start_local),
        p50: s.processing_minutes_p50.to_string(),
        p90: s.processing_minutes_p90.to_string(),
        weekend_source: s.operates_weekend_source,
        weekend_payout: s.operates_weekend_payout,
        payout_open: hm(s.payout_open_vn),
        payout_close: hm(s.payout_close_vn),
        cash_payin_info: p.map(|p| p.cash_payin_info.clone()).unwrap_or_default(),
        website_url: p.map(|p| p.website_url.clone()).unwrap_or_default(),
        under_review: p.is_some_and(|p| p.under_review),
    }
}

#[derive(Deserialize)]
struct NewProductQuery {
    provider: Uuid,
}

async fn new_product(
    State(st): State<AppState>,
    v: Viewer,
    Query(q): Query<NewProductQuery>,
) -> Response {
    let _u = staff!(v, "/admin/providers");
    done(
        async {
            let (name,): (String,) = sqlx::query_as("select name from providers where id = $1")
                .bind(q.provider)
                .fetch_optional(&st.pool)
                .await?
                .ok_or_else(|| AppError::NotFound("nhà cung cấp".into()))?;
            Ok(render(&ProductPage {
                nav: nav(&v, &st),
                section: "providers",
                product_id: None,
                provider_id: q.provider,
                provider_name: name,
                form: form_view(None, corridor_opts(&st, "JP-VN-JPY-VND").await?),
                fees: vec![],
                rates: vec![],
                mid_line: String::new(),
                saved: false,
                message: None,
            }))
        }
        .await,
    )
}

async fn product_page(
    st: &AppState,
    v: &Viewer,
    id: Uuid,
    saved: bool,
    message: Option<String>,
) -> AppResult<Response> {
    let p = sqlx::query_as::<_, ProductEditRow>(
        "select p.id, p.provider_id, pv.name as provider_name, p.corridor_code, p.pay_in, p.payout, p.fee_mode, p.payout_fee_vnd,
                p.limit_min, p.limit_max, p.vnd_rounding, p.schedule, p.cash_payin_info, p.website_url, p.status, p.under_review
         from products p join providers pv on pv.id = p.provider_id where p.id = $1",
    )
    .bind(id)
    .fetch_optional(&st.pool)
    .await?
    .ok_or_else(|| AppError::NotFound("sản phẩm".into()))?;
    let fees = sqlx::query_as::<_, (i32, DateTime<Utc>, Json<Vec<FeeTier>>)>("select version, valid_from, tiers from fee_schedules where product_id = $1 order by version desc")
        .bind(id)
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|(version, valid_from, Json(tiers))| FeeVersionView {
            version,
            valid_from: fmt::when(valid_from, eta::VN_TZ),
            tiers: tiers
                .iter()
                .map(|t| {
                    let range = match t.max_amount {
                        Some(m) => format!("[{}, {})", fmt_dec(t.min_amount), fmt_dec(m)),
                        None => format!("≥ {}", fmt_dec(t.min_amount)),
                    };
                    let mut s = format!("{range}: {} + {}%", fmt_dec(t.fixed), fmt_dec(t.pct * Decimal::ONE_HUNDRED));
                    if let Some(x) = t.min_fee {
                        s.push_str(&format!(", tối thiểu {}", fmt_dec(x)));
                    }
                    if let Some(x) = t.max_fee {
                        s.push_str(&format!(", tối đa {}", fmt_dec(x)));
                    }
                    s
                })
                .collect::<Vec<_>>()
                .join(" · "),
        })
        .collect();
    let rates = sqlx::query_as::<_, (i64, DateTime<Utc>, Decimal, Decimal, String, String)>(
        "select id, captured_at, rate, min_amount, source, status from provider_rates where product_id = $1 order by captured_at desc limit 15",
    )
    .bind(id)
    .fetch_all(&st.pool)
    .await?
    .into_iter()
    .map(|(rid, t, rate, min, source, status)| RateView {
        id: rid,
        captured_at: fmt::when(t, eta::VN_TZ),
        rate: fmt::rate(rate),
        min_amount: fmt_dec(min),
        source,
        quarantined: status == "QUARANTINED",
        status,
    })
    .collect();
    let corridor = db::corridor(&st.pool, &p.corridor_code).await?;
    let mid_line = match corridor {
        Some(c) => match db::latest_mid(&st.pool, &c.pair()).await? {
            Some(m) => format!(
                "Tỷ giá thị trường {} = {} ({})",
                c.pair(),
                fmt::rate(m.rate),
                fmt::ago(m.captured_at, Utc::now())
            ),
            None => "Chưa có tỷ giá thị trường".into(),
        },
        None => String::new(),
    };
    Ok(render(&ProductPage {
        nav: nav(v, st),
        section: "providers",
        product_id: Some(p.id),
        provider_id: p.provider_id,
        provider_name: p.provider_name.clone(),
        form: form_view(Some(&p), corridor_opts(st, &p.corridor_code).await?),
        fees,
        rates,
        mid_line,
        saved,
        message,
    }))
}

async fn product(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Query(q): Query<SavedQuery>,
) -> Response {
    let _u = staff!(v, "/admin/providers");
    done(product_page(&st, &v, id, q.saved.is_some(), None).await)
}

#[derive(Deserialize)]
struct ProductForm {
    csrf: String,
    provider_id: Option<Uuid>,
    corridor_code: String,
    pay_in: String,
    payout: String,
    fee_mode: String,
    payout_fee_vnd: String,
    limit_min: String,
    #[serde(default)]
    limit_max: String,
    vnd_rounding: String,
    #[serde(default)]
    cutoff: String,
    processing_start: String,
    p50: String,
    p90: String,
    weekend_source: Option<String>,
    weekend_payout: Option<String>,
    payout_open: String,
    payout_close: String,
    #[serde(default)]
    cash_payin_info: String,
    #[serde(default)]
    website_url: String,
    #[serde(default)]
    status: String,
    under_review: Option<String>,
    /// Biểu phí ban đầu khi tạo sản phẩm mới.
    #[serde(default)]
    initial_fee: String,
}

struct ParsedProduct {
    pay_in: String,
    payout: String,
    fee_mode: String,
    payout_fee_vnd: Decimal,
    limit_min: Decimal,
    limit_max: Option<Decimal>,
    vnd_rounding: String,
    schedule: eta::ProductSchedule,
    status: &'static str,
}

fn parse_product(f: &ProductForm, tz: chrono_tz::Tz) -> AppResult<ParsedProduct> {
    let pick = |v: &str, list: &[(&str, &str)], name: &str| -> AppResult<String> {
        list.iter()
            .find(|(k, _)| *k == v)
            .map(|(k, _)| (*k).to_string())
            .ok_or_else(|| AppError::field(name, "ENUM", &format!("{name} không hợp lệ")))
    };
    let p50: i64 = f
        .p50
        .trim()
        .parse()
        .map_err(|_| AppError::field("p50", "FORMAT", "Thời gian xử lý phải là số phút."))?;
    let p90: i64 = f
        .p90
        .trim()
        .parse()
        .map_err(|_| AppError::field("p90", "FORMAT", "Thời gian xử lý phải là số phút."))?;
    if p50 < 0 || p90 < p50 || p90 > 60 * 24 * 14 {
        return Err(AppError::field(
            "p90",
            "RANGE",
            "Cần 0 ≤ p50 ≤ p90 ≤ 14 ngày.",
        ));
    }
    let limit_min = dec_field("limit_min", &f.limit_min)?;
    let limit_max = dec_opt("limit_max", &f.limit_max)?;
    if limit_max.is_some_and(|m| m < limit_min) {
        return Err(AppError::field(
            "limit_max",
            "RANGE",
            "Hạn mức tối đa phải ≥ tối thiểu.",
        ));
    }
    Ok(ParsedProduct {
        pay_in: pick(&f.pay_in, PAY_IN, "pay_in")?,
        payout: pick(&f.payout, PAYOUT, "payout")?,
        fee_mode: pick(&f.fee_mode, FEE_MODES, "fee_mode")?,
        payout_fee_vnd: dec_field("payout_fee_vnd", &f.payout_fee_vnd)?,
        limit_min,
        limit_max,
        vnd_rounding: pick(&f.vnd_rounding, ROUNDINGS, "vnd_rounding")?,
        schedule: eta::ProductSchedule {
            source_tz: tz,
            cutoff_local: if f.cutoff.trim().is_empty() {
                None
            } else {
                Some(time_field("cutoff", &f.cutoff)?)
            },
            processing_start_local: time_field("processing_start", &f.processing_start)?,
            operates_weekend_source: f.weekend_source.is_some(),
            operates_weekend_payout: f.weekend_payout.is_some(),
            payout_open_vn: time_field("payout_open", &f.payout_open)?,
            payout_close_vn: time_field("payout_close", &f.payout_close)?,
            processing_minutes_p50: p50,
            processing_minutes_p90: p90,
        },
        status: if f.status == "INACTIVE" {
            "INACTIVE"
        } else {
            "ACTIVE"
        },
    })
}

async fn corridor_tz(st: &AppState, code: &str) -> AppResult<chrono_tz::Tz> {
    let row: Option<(String,)> = sqlx::query_as("select source_tz from corridors where code = $1")
        .bind(code)
        .fetch_optional(&st.pool)
        .await?;
    let (tz,) = row
        .ok_or_else(|| AppError::field("corridor_code", "NOT_FOUND", "Hành lang không tồn tại."))?;
    Ok(tz.parse().unwrap_or(chrono_tz::Asia::Tokyo))
}

async fn create_product(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<ProductForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    done(async {
        v.check_csrf(&f.csrf)?;
        let provider_id = f.provider_id.ok_or_else(|| AppError::field("provider_id", "REQUIRED", "Thiếu nhà cung cấp."))?;
        let p = parse_product(&f, corridor_tz(&st, &f.corridor_code).await?)?;
        let fee = dec_opt("initial_fee", &f.initial_fee)?.unwrap_or_default();
        let mut tx = st.pool.begin().await?;
        let (id,): (Uuid,) = sqlx::query_as(
            "insert into products (provider_id, corridor_code, pay_in, payout, fee_mode, payout_fee_vnd, limit_min, limit_max, vnd_rounding, schedule, cash_payin_info, website_url, status)
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13) returning id",
        )
        .bind(provider_id)
        .bind(&f.corridor_code)
        .bind(&p.pay_in)
        .bind(&p.payout)
        .bind(&p.fee_mode)
        .bind(p.payout_fee_vnd)
        .bind(p.limit_min)
        .bind(p.limit_max)
        .bind(&p.vnd_rounding)
        .bind(Json(&p.schedule))
        .bind(f.cash_payin_info.trim())
        .bind(f.website_url.trim())
        .bind(p.status)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query("insert into fee_schedules (product_id, version, valid_from, tiers, created_by) values ($1, 1, now(), $2, $3)")
            .bind(id)
            .bind(Json(vec![FeeTier::flat(fee)]))
            .bind(&u.email)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        audit(&st, &u, "create", "product", &id.to_string(), serde_json::json!({ "provider_id": provider_id, "pay_in": p.pay_in, "payout": p.payout, "fee": fee })).await;
        Ok(Redirect::to(&format!("/admin/products/{id}?saved=1")).into_response())
    }
    .await)
}

async fn update_product(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<ProductForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    let res = async {
        v.check_csrf(&f.csrf)?;
        let p = parse_product(&f, corridor_tz(&st, &f.corridor_code).await?)?;
        sqlx::query(
            "update products set corridor_code = $2, pay_in = $3, payout = $4, fee_mode = $5, payout_fee_vnd = $6, limit_min = $7, limit_max = $8,
                    vnd_rounding = $9, schedule = $10, cash_payin_info = $11, website_url = $12, status = $13, under_review = $14 where id = $1",
        )
        .bind(id)
        .bind(&f.corridor_code)
        .bind(&p.pay_in)
        .bind(&p.payout)
        .bind(&p.fee_mode)
        .bind(p.payout_fee_vnd)
        .bind(p.limit_min)
        .bind(p.limit_max)
        .bind(&p.vnd_rounding)
        .bind(Json(&p.schedule))
        .bind(f.cash_payin_info.trim())
        .bind(f.website_url.trim())
        .bind(p.status)
        .bind(f.under_review.is_some())
        .execute(&st.pool)
        .await?;
        audit(&st, &u, "update", "product", &id.to_string(), serde_json::json!({ "pay_in": p.pay_in, "payout": p.payout, "status": p.status })).await;
        Ok::<_, AppError>(Redirect::to(&format!("/admin/products/{id}?saved=1")).into_response())
    }
    .await;
    match res {
        Ok(r) => r,
        Err(e @ AppError::Validation(_)) => {
            done(product_page(&st, &v, id, false, Some(e.user_message())).await)
        }
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct FeeForm {
    csrf: String,
    #[serde(default)]
    min1: String,
    #[serde(default)]
    max1: String,
    #[serde(default)]
    fixed1: String,
    #[serde(default)]
    pct1: String,
    #[serde(default)]
    minfee1: String,
    #[serde(default)]
    maxfee1: String,
    #[serde(default)]
    min2: String,
    #[serde(default)]
    max2: String,
    #[serde(default)]
    fixed2: String,
    #[serde(default)]
    pct2: String,
    #[serde(default)]
    minfee2: String,
    #[serde(default)]
    maxfee2: String,
    #[serde(default)]
    min3: String,
    #[serde(default)]
    max3: String,
    #[serde(default)]
    fixed3: String,
    #[serde(default)]
    pct3: String,
    #[serde(default)]
    minfee3: String,
    #[serde(default)]
    maxfee3: String,
}

fn tier(
    min: &str,
    max: &str,
    fixed: &str,
    pct: &str,
    minfee: &str,
    maxfee: &str,
) -> AppResult<Option<FeeTier>> {
    if min.trim().is_empty() && fixed.trim().is_empty() && pct.trim().is_empty() {
        return Ok(None);
    }
    Ok(Some(FeeTier {
        min_amount: dec_opt("min", min)?.unwrap_or_default(),
        max_amount: dec_opt("max", max)?,
        fixed: dec_opt("fixed", fixed)?.unwrap_or_default(),
        pct: dec_opt("pct", pct)?.unwrap_or_default() / Decimal::ONE_HUNDRED,
        min_fee: dec_opt("min_fee", minfee)?,
        max_fee: dec_opt("max_fee", maxfee)?,
    }))
}

async fn add_fee_schedule(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<FeeForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    let res = async {
        v.check_csrf(&f.csrf)?;
        let tiers: Vec<FeeTier> = [
            tier(&f.min1, &f.max1, &f.fixed1, &f.pct1, &f.minfee1, &f.maxfee1)?,
            tier(&f.min2, &f.max2, &f.fixed2, &f.pct2, &f.minfee2, &f.maxfee2)?,
            tier(&f.min3, &f.max3, &f.fixed3, &f.pct3, &f.minfee3, &f.maxfee3)?,
        ]
        .into_iter()
        .flatten()
        .collect();
        if tiers.is_empty() {
            return Err(AppError::field("tiers", "REQUIRED", "Cần ít nhất một bậc phí."));
        }
        if tiers.iter().any(|t| t.fixed < Decimal::ZERO || t.pct < Decimal::ZERO || t.max_amount.is_some_and(|m| m <= t.min_amount)) {
            return Err(AppError::field("tiers", "RANGE", "Phí không được âm và mỗi bậc phải có tối đa > tối thiểu."));
        }
        let (version,): (i32,) = sqlx::query_as(
            "insert into fee_schedules (product_id, version, valid_from, tiers, created_by)
             values ($1, coalesce((select max(version) from fee_schedules where product_id = $1), 0) + 1, now(), $2, $3) returning version",
        )
        .bind(id)
        .bind(Json(&tiers))
        .bind(&u.email)
        .fetch_one(&st.pool)
        .await?;
        audit(&st, &u, "create", "fee_schedule", &id.to_string(), serde_json::json!({ "version": version, "tiers": tiers })).await;
        Ok::<_, AppError>(Redirect::to(&format!("/admin/products/{id}?saved=1")).into_response())
    }
    .await;
    match res {
        Ok(r) => r,
        Err(e @ AppError::Validation(_)) => {
            done(product_page(&st, &v, id, false, Some(e.user_message())).await)
        }
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct RateForm {
    csrf: String,
    rate: String,
    #[serde(default)]
    min_amount: String,
}

/// FR-ADM-003 + BR-19: tỷ giá lệch > 5% so với thị trường phải được người thứ hai duyệt.
async fn add_rate(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<RateForm>,
) -> Response {
    let u = staff!(v, "/admin/providers");
    let res = async {
        v.check_csrf(&f.csrf)?;
        let rate = dec_field("rate", &f.rate)?;
        if rate <= Decimal::ZERO {
            return Err(AppError::field("rate", "MIN", "Tỷ giá phải lớn hơn 0."));
        }
        let min_amount = dec_opt("min_amount", &f.min_amount)?.unwrap_or_default();
        let (corridor,): (String,) = sqlx::query_as("select corridor_code from products where id = $1").bind(id).fetch_one(&st.pool).await?;
        let pair = db::corridor(&st.pool, &corridor).await?.map(|c| c.pair()).unwrap_or_default();
        let mid = db::latest_mid(&st.pool, &pair).await?.map(|m| m.rate);
        let quarantine = mid.is_some_and(|m| ((rate - m) / m).abs() > Decimal::new(5, 2));
        let status = if quarantine { "QUARANTINED" } else { "PUBLISHED" };
        sqlx::query("insert into provider_rates (product_id, captured_at, min_amount, rate, source, status, created_by) values ($1, now(), $2, $3, 'MANUAL', $4, $5)")
            .bind(id)
            .bind(min_amount)
            .bind(rate)
            .bind(status)
            .bind(u.id)
            .execute(&st.pool)
            .await?;
        audit(&st, &u, "create", "provider_rate", &id.to_string(), serde_json::json!({ "rate": rate, "status": status })).await;
        if quarantine {
            return product_page(&st, &v, id, false, Some("Tỷ giá lệch hơn 5% so với thị trường nên đang chờ một người khác duyệt (BR-19).".into())).await;
        }
        Ok::<_, AppError>(Redirect::to(&format!("/admin/products/{id}?saved=1")).into_response())
    }
    .await;
    match res {
        Ok(r) => r,
        Err(e @ AppError::Validation(_)) => {
            done(product_page(&st, &v, id, false, Some(e.user_message())).await)
        }
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct CsrfOnly {
    csrf: String,
}

async fn decide_rate(st: AppState, v: Viewer, id: i64, f: CsrfOnly, approve: bool) -> Response {
    let u = staff!(v, "/admin");
    done(async {
        v.check_csrf(&f.csrf)?;
        let row: Option<(Uuid, Option<Uuid>)> = sqlx::query_as("select product_id, created_by from provider_rates where id = $1 and status = 'QUARANTINED'").bind(id).fetch_optional(&st.pool).await?;
        let (product_id, creator) = row.ok_or_else(|| AppError::NotFound("tỷ giá chờ duyệt".into()))?;
        if approve && creator == Some(u.id) {
            return Err(AppError::field("approved_by", "SAME_USER", "Người nhập không được tự duyệt (maker–checker)."));
        }
        let status = if approve { "PUBLISHED" } else { "REJECTED" };
        sqlx::query("update provider_rates set status = $2, approved_by = $3 where id = $1").bind(id).bind(status).bind(u.id).execute(&st.pool).await?;
        audit(&st, &u, if approve { "approve" } else { "reject" }, "provider_rate", &id.to_string(), serde_json::json!({ "product_id": product_id })).await;
        Ok(Redirect::to("/admin").into_response())
    }
    .await)
}

async fn approve_rate(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<i64>,
    Form(f): Form<CsrfOnly>,
) -> Response {
    decide_rate(st, v, id, f, true).await
}

async fn reject_rate(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<i64>,
    Form(f): Form<CsrfOnly>,
) -> Response {
    decide_rate(st, v, id, f, false).await
}

// ---------------------------------------------------------------------------
// Ngày lễ
// ---------------------------------------------------------------------------

struct HolidayView {
    country: String,
    date: String,
    date_iso: String,
    name: String,
}

#[derive(Template)]
#[template(path = "admin/holidays.html")]
struct HolidaysPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<HolidayView>,
    message: Option<String>,
}

async fn holidays_page(st: &AppState, v: &Viewer, message: Option<String>) -> AppResult<Response> {
    let rows = sqlx::query_as::<_, (String, NaiveDate, String)>("select country, date, name from holidays where date >= current_date - 30 order by date, country")
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|(country, date, name)| HolidayView { country, date: date.format("%d/%m/%Y").to_string(), date_iso: date.to_string(), name })
        .collect();
    Ok(render(&HolidaysPage {
        nav: nav(v, st),
        section: "holidays",
        rows,
        message,
    }))
}

async fn holidays(State(st): State<AppState>, v: Viewer) -> Response {
    let _u = staff!(v, "/admin/holidays");
    done(holidays_page(&st, &v, None).await)
}

#[derive(Deserialize)]
struct HolidayForm {
    csrf: String,
    /// Mỗi dòng: `VN,2027-09-03,Quốc khánh`
    csv: String,
}

async fn add_holidays(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<HolidayForm>,
) -> Response {
    let u = staff!(v, "/admin/holidays");
    done(async {
        v.check_csrf(&f.csrf)?;
        let (mut ok, mut bad) = (0, Vec::new());
        for (i, line) in f.csv.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
            let parts: Vec<&str> = line.splitn(3, ',').map(str::trim).collect();
            let parsed = match parts.as_slice() {
                [c, d, n] if c.len() == 2 => NaiveDate::parse_from_str(d, "%Y-%m-%d").ok().map(|d| (c.to_uppercase(), d, n.to_string())),
                _ => None,
            };
            match parsed {
                Some((c, d, n)) => {
                    sqlx::query("insert into holidays (country, date, name) values ($1, $2, $3) on conflict (country, date) do update set name = excluded.name")
                        .bind(&c)
                        .bind(d)
                        .bind(&n)
                        .execute(&st.pool)
                        .await?;
                    ok += 1;
                }
                None => bad.push(i + 1),
            }
        }
        audit(&st, &u, "import", "holidays", "-", serde_json::json!({ "imported": ok, "bad_lines": bad })).await;
        let msg = if bad.is_empty() { format!("Đã lưu {ok} ngày.") } else { format!("Đã lưu {ok} ngày; bỏ qua dòng {:?} (sai định dạng).", bad) };
        holidays_page(&st, &v, Some(msg)).await
    }
    .await)
}

#[derive(Deserialize)]
struct HolidayDelete {
    csrf: String,
    country: String,
    date: NaiveDate,
}

async fn delete_holiday(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<HolidayDelete>,
) -> Response {
    let u = staff!(v, "/admin/holidays");
    done(
        async {
            v.check_csrf(&f.csrf)?;
            sqlx::query("delete from holidays where country = $1 and date = $2")
                .bind(&f.country)
                .bind(f.date)
                .execute(&st.pool)
                .await?;
            audit(
                &st,
                &u,
                "delete",
                "holiday",
                &format!("{}:{}", f.country, f.date),
                serde_json::json!({}),
            )
            .await;
            Ok(Redirect::to("/admin/holidays").into_response())
        }
        .await,
    )
}

// ---------------------------------------------------------------------------
// Ưu đãi
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct PromoRow {
    id: Uuid,
    provider: String,
    pay_in: String,
    payout: String,
    title: String,
    kind: String,
    value: Decimal,
    code: Option<String>,
    new_customer_only: bool,
    ends_at: DateTime<Utc>,
    status: String,
}

struct PromoView {
    id: Uuid,
    provider: String,
    method: String,
    title: String,
    kind: String,
    value: String,
    code: String,
    new_customer_only: bool,
    ends_at: String,
    status: String,
    expired: bool,
}

#[derive(Template)]
#[template(path = "admin/promos.html")]
struct PromosPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<PromoView>,
    products: Vec<Opt>,
    kinds: Vec<Opt>,
    message: Option<String>,
}

async fn promos_page(st: &AppState, v: &Viewer, message: Option<String>) -> AppResult<Response> {
    let now = Utc::now();
    let rows = sqlx::query_as::<_, PromoRow>(
        "select pr.id, pv.name as provider, p.pay_in, p.payout, pr.title, pr.kind, pr.value, pr.code, pr.new_customer_only, pr.ends_at, pr.status
         from promos pr join products p on p.id = pr.product_id join providers pv on pv.id = p.provider_id order by pr.ends_at desc",
    )
    .fetch_all(&st.pool)
    .await?
    .into_iter()
    .map(|r| PromoView {
        id: r.id,
        provider: r.provider,
        method: method_line(&r.pay_in, &r.payout),
        title: r.title,
        kind: PROMO_KINDS.iter().find(|(k, _)| *k == r.kind).map(|(_, l)| (*l).to_string()).unwrap_or(r.kind),
        value: fmt_dec(r.value),
        code: r.code.unwrap_or_default(),
        new_customer_only: r.new_customer_only,
        expired: r.ends_at <= now,
        ends_at: fmt::when(r.ends_at, eta::VN_TZ),
        status: r.status,
    })
    .collect();
    let products = sqlx::query_as::<_, (Uuid, String, String, String)>(
        "select p.id, pv.name, p.pay_in, p.payout from products p join providers pv on pv.id = p.provider_id where p.status = 'ACTIVE' order by pv.name",
    )
    .fetch_all(&st.pool)
    .await?
    .into_iter()
    .map(|(id, name, pi, po)| Opt { value: id.to_string(), label: format!("{name} · {}", method_line(&pi, &po)), selected: false })
    .collect();
    Ok(render(&PromosPage {
        nav: nav(v, st),
        section: "promos",
        rows,
        products,
        kinds: opts(PROMO_KINDS, "FEE_WAIVER"),
        message,
    }))
}

async fn promos(State(st): State<AppState>, v: Viewer) -> Response {
    let _u = staff!(v, "/admin/promos");
    done(promos_page(&st, &v, None).await)
}

#[derive(Deserialize)]
struct PromoForm {
    csrf: String,
    product_id: Uuid,
    title: String,
    kind: String,
    #[serde(default)]
    value: String,
    #[serde(default)]
    code: String,
    new_customer_only: Option<String>,
    #[serde(default)]
    min_amount: String,
    #[serde(default)]
    max_amount: String,
    ends_on: NaiveDate,
    #[serde(default)]
    terms: String,
    #[serde(default)]
    source_url: String,
}

async fn create_promo(State(st): State<AppState>, v: Viewer, Form(f): Form<PromoForm>) -> Response {
    let u = staff!(v, "/admin/promos");
    let res = async {
        v.check_csrf(&f.csrf)?;
        if !PROMO_KINDS.iter().any(|(k, _)| *k == f.kind) || f.title.trim().is_empty() {
            return Err(AppError::field("kind", "ENUM", "Cần tiêu đề và loại ưu đãi hợp lệ."));
        }
        let ends_at = f.ends_on.and_hms_opt(16, 59, 59).map(|d| d.and_utc()).ok_or_else(|| AppError::field("ends_on", "FORMAT", "Ngày kết thúc không hợp lệ"))?;
        let (id,): (Uuid,) = sqlx::query_as(
            "insert into promos (product_id, title, kind, value, code, new_customer_only, min_amount, max_amount, ends_at, terms, source_url)
             values ($1, $2, $3, $4, nullif($5, ''), $6, $7, $8, $9, $10, $11) returning id",
        )
        .bind(f.product_id)
        .bind(f.title.trim())
        .bind(&f.kind)
        .bind(dec_opt("value", &f.value)?.unwrap_or_default())
        .bind(f.code.trim())
        .bind(f.new_customer_only.is_some())
        .bind(dec_opt("min_amount", &f.min_amount)?.unwrap_or_default())
        .bind(dec_opt("max_amount", &f.max_amount)?)
        .bind(ends_at)
        .bind(f.terms.trim())
        .bind(f.source_url.trim())
        .fetch_one(&st.pool)
        .await?;
        audit(&st, &u, "create", "promo", &id.to_string(), serde_json::json!({ "title": f.title, "kind": f.kind })).await;
        Ok::<_, AppError>(Redirect::to("/admin/promos").into_response())
    }
    .await;
    match res {
        Ok(r) => r,
        Err(e @ AppError::Validation(_)) => {
            done(promos_page(&st, &v, Some(e.user_message())).await)
        }
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct StatusForm {
    csrf: String,
    status: String,
}

async fn update_promo(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<StatusForm>,
) -> Response {
    let u = staff!(v, "/admin/promos");
    done(
        async {
            v.check_csrf(&f.csrf)?;
            let status = match f.status.as_str() {
                "ACTIVE" | "UNDER_REVIEW" | "EXPIRED" => f.status.clone(),
                _ => {
                    return Err(AppError::field(
                        "status",
                        "ENUM",
                        "Trạng thái không hợp lệ.",
                    ))
                }
            };
            sqlx::query("update promos set status = $2 where id = $1")
                .bind(id)
                .bind(&status)
                .execute(&st.pool)
                .await?;
            audit(
                &st,
                &u,
                "update_status",
                "promo",
                &id.to_string(),
                serde_json::json!({ "status": status }),
            )
            .await;
            Ok(Redirect::to("/admin/promos").into_response())
        }
        .await,
    )
}

// ---------------------------------------------------------------------------
// Báo sai giá
// ---------------------------------------------------------------------------

#[derive(FromRow)]
struct ReportRow {
    id: i64,
    product_id: Uuid,
    provider: String,
    pay_in: String,
    payout: String,
    reason: String,
    observed_rate: Option<Decimal>,
    observed_fee: Option<Decimal>,
    note: String,
    status: String,
    created_at: DateTime<Utc>,
}

struct ReportView {
    id: i64,
    product_id: Uuid,
    provider: String,
    method: String,
    reason: &'static str,
    observed: String,
    note: String,
    status: String,
    open: bool,
    created_at: String,
}

#[derive(Template)]
#[template(path = "admin/reports.html")]
struct ReportsPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<ReportView>,
}

pub fn report_reason_label(r: &str) -> &'static str {
    match r {
        "RATE_DIFFERENT" => "Tỷ giá khác",
        "FEE_DIFFERENT" => "Phí khác",
        "METHOD_UNAVAILABLE" => "Không còn hỗ trợ phương thức",
        _ => "Khác",
    }
}

async fn reports(State(st): State<AppState>, v: Viewer) -> Response {
    let _u = staff!(v, "/admin/reports");
    done(async {
        let rows = sqlx::query_as::<_, ReportRow>(
            "select r.id, r.product_id, pv.name as provider, p.pay_in, p.payout, r.reason, r.observed_rate, r.observed_fee, r.note, r.status, r.created_at
             from price_reports r join products p on p.id = r.product_id join providers pv on pv.id = p.provider_id
             order by (r.status = 'OPEN') desc, r.created_at desc limit 200",
        )
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|r| ReportView {
            id: r.id,
            product_id: r.product_id,
            provider: r.provider,
            method: method_line(&r.pay_in, &r.payout),
            reason: report_reason_label(&r.reason),
            observed: [r.observed_rate.map(|x| format!("tỷ giá {}", fmt::rate(x))), r.observed_fee.map(|x| format!("phí {}", fmt_dec(x)))].into_iter().flatten().collect::<Vec<_>>().join(", "),
            note: r.note,
            open: r.status == "OPEN",
            status: r.status,
            created_at: fmt::when(r.created_at, eta::VN_TZ),
        })
        .collect();
        Ok(render(&ReportsPage { nav: nav(&v, &st), section: "reports", rows }))
    }
    .await)
}

async fn resolve_report(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<i64>,
    Form(f): Form<StatusForm>,
) -> Response {
    let u = staff!(v, "/admin/reports");
    done(async {
        v.check_csrf(&f.csrf)?;
        let status = match f.status.as_str() {
            "RESOLVED" | "REJECTED" => f.status.clone(),
            _ => return Err(AppError::field("status", "ENUM", "Trạng thái không hợp lệ.")),
        };
        let (product_id,): (Uuid,) = sqlx::query_as("update price_reports set status = $2 where id = $1 returning product_id").bind(id).bind(&status).fetch_one(&st.pool).await?;
        // Hết báo cáo mở thì gỡ nhãn "Đang kiểm tra lại" (BR-21).
        sqlx::query("update products set under_review = false where id = $1 and not exists (select 1 from price_reports where product_id = $1 and status = 'OPEN')").bind(product_id).execute(&st.pool).await?;
        audit(&st, &u, "resolve", "price_report", &id.to_string(), serde_json::json!({ "status": status })).await;
        Ok(Redirect::to("/admin/reports").into_response())
    }
    .await)
}

// ---------------------------------------------------------------------------
// Người dùng & nhật ký
// ---------------------------------------------------------------------------

struct UserView {
    id: Uuid,
    email: String,
    display_name: String,
    roles: Vec<Opt>,
    created_at: String,
    is_self: bool,
}

#[derive(Template)]
#[template(path = "admin/users.html")]
struct UsersPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<UserView>,
    can_edit: bool,
}

const ROLES: &[(&str, &str)] = &[
    ("MEMBER", "Thành viên"),
    ("DATA_OPS", "Vận hành dữ liệu"),
    ("ADMIN", "Quản trị"),
];

async fn users(State(st): State<AppState>, v: Viewer) -> Response {
    let u = staff!(v, "/admin/users");
    done(async {
        let rows = sqlx::query_as::<_, (Uuid, String, String, String, DateTime<Utc>)>("select id, email, display_name, role, created_at from users order by created_at desc limit 500")
            .fetch_all(&st.pool)
            .await?
            .into_iter()
            .map(|(id, email, display_name, role, created_at)| UserView {
                is_self: id == u.id,
                id,
                email,
                display_name,
                roles: opts(ROLES, &role),
                created_at: fmt::when(created_at, eta::VN_TZ),
            })
            .collect();
        Ok(render(&UsersPage { nav: nav(&v, &st), section: "users", rows, can_edit: u.is_admin() }))
    }
    .await)
}

#[derive(Deserialize)]
struct RoleForm {
    csrf: String,
    role: String,
}

async fn update_user(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<RoleForm>,
) -> Response {
    let u = staff!(v, "/admin/users");
    done(
        async {
            v.check_csrf(&f.csrf)?;
            if !u.is_admin() {
                return Err(AppError::field(
                    "role",
                    "FORBIDDEN",
                    "Chỉ quản trị viên được đổi vai trò.",
                ));
            }
            if id == u.id {
                return Err(AppError::field(
                    "role",
                    "SELF",
                    "Không thể tự đổi vai trò của mình.",
                ));
            }
            if !ROLES.iter().any(|(k, _)| *k == f.role) {
                return Err(AppError::field("role", "ENUM", "Vai trò không hợp lệ."));
            }
            sqlx::query("update users set role = $2 where id = $1")
                .bind(id)
                .bind(&f.role)
                .execute(&st.pool)
                .await?;
            audit(
                &st,
                &u,
                "update_role",
                "user",
                &id.to_string(),
                serde_json::json!({ "role": f.role }),
            )
            .await;
            Ok(Redirect::to("/admin/users").into_response())
        }
        .await,
    )
}

struct AuditView {
    at: String,
    actor: String,
    action: String,
    entity: String,
    entity_id: String,
    after: String,
}

#[derive(Template)]
#[template(path = "admin/audit.html")]
struct AuditPage {
    nav: Nav,
    section: &'static str,
    rows: Vec<AuditView>,
}

async fn audit_page(State(st): State<AppState>, v: Viewer) -> Response {
    let _u = staff!(v, "/admin/audit");
    done(async {
        let rows = sqlx::query_as::<_, (DateTime<Utc>, String, String, String, String, Option<Json<serde_json::Value>>)>(
            "select created_at, actor, action, entity, entity_id, after from audit_logs order by created_at desc limit 300",
        )
        .fetch_all(&st.pool)
        .await?
        .into_iter()
        .map(|(at, actor, action, entity, entity_id, after)| AuditView {
            at: fmt::when(at, eta::VN_TZ),
            actor,
            action,
            entity,
            entity_id,
            after: after.map(|j| j.0.to_string()).unwrap_or_default(),
        })
        .collect();
        Ok(render(&AuditPage { nav: nav(&v, &st), section: "audit", rows }))
    }
    .await)
}

/// Kịch bản demo (chỉ khi `DEMO_MODE=true`): đẩy tỷ giá vượt ngưỡng cảnh báo cao nhất đang bật.
async fn demo(State(st): State<AppState>, v: Viewer, Form(f): Form<CsrfOnly>) -> Response {
    let u = staff!(v, "/admin");
    done(async {
        v.check_csrf(&f.csrf)?;
        if !st.config.demo_mode {
            return Err(AppError::field("demo", "DISABLED", "Chỉ dùng được khi DEMO_MODE=true."));
        }
        let (rate, fired) = crate::notify::demo_cross_threshold(&st).await?;
        audit(&st, &u, "demo_cross_threshold", "mid_rate", "JPY-VND", serde_json::json!({ "rate": rate, "fired": fired })).await;
        Ok(crate::views::message(nav(&v, &st), axum::http::StatusCode::OK, "Đã chạy kịch bản demo", &format!("Tỷ giá mô phỏng mới: {}. Số cảnh báo đã kích hoạt: {fired}. Tin nhắn đang được gửi.", fmt::rate(rate)), "/admin"))
    }
    .await)
}

/// Dùng trong test và lệnh `make-admin`.
pub async fn set_role(pool: &sqlx::PgPool, email: &str, role: &str) -> anyhow::Result<()> {
    let email = email.trim().to_lowercase();
    sqlx::query("insert into users (email, role) values ($1, $2) on conflict (email) do update set role = excluded.role").bind(&email).bind(role).execute(pool).await?;
    Ok(())
}
