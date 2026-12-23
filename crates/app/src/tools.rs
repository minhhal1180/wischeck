//! Trang công cụ (F11, F12, F20), mở lại so sánh, phiếu gửi người nhà (F13),
//! báo sai giá (UC-07, BR-21) và trang phương pháp tính.

use crate::auth::Viewer;
use crate::card::{self, CardData};
use crate::db;
use crate::dto::*;
use crate::error::{AppError, AppResult};
use crate::fmt;
use crate::service;
use crate::state::AppState;
use crate::views::{message, render, Nav, Opt};
use crate::web::{pay_in_label, payout_label};
use askama::Template;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use axum::{Form, Router};
use chrono::Utc;
use quote_engine::OvertimeLine;
use rust_decimal::Decimal;
use serde::Deserialize;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/cong-cu", get(hub))
        .route("/cong-cu/gop-don", get(batch))
        .route("/cong-cu/chia-luong", get(split))
        .route("/cong-cu/quy-doi-luong", get(salary))
        .route("/c/{id}", get(reopen))
        .route("/c/{id}/phieu", get(card_page))
        .route("/c/{id}/card.png", get(card_png))
        .route("/bao-sai-gia", get(report_form).post(report_submit))
        .route("/phuong-phap", get(method_page))
}

/// Hành lang đang chọn trên trang công cụ (ô chọn + đơn vị tiền).
struct CorridorPick {
    code: String,
    corridors: Vec<Opt>,
    currency: String,
    symbol: String,
    default_amount: Decimal,
}

async fn pick(st: &AppState, code: &Option<String>) -> CorridorPick {
    let all = db::corridors(&st.pool).await.unwrap_or_default();
    let chosen = code
        .as_deref()
        .and_then(|c| all.iter().find(|x| x.code == c))
        .or_else(|| all.iter().find(|x| x.code == crate::ingest::CORRIDOR))
        .or(all.first())
        .cloned();
    let code = chosen
        .as_ref()
        .map(|c| c.code.clone())
        .unwrap_or_else(|| crate::ingest::CORRIDOR.into());
    let cur = chosen
        .as_ref()
        .map(|c| c.currency())
        .unwrap_or(domain::Currency::JPY);
    CorridorPick {
        corridors: crate::admin::corridor_opts(st, &code)
            .await
            .unwrap_or_default(),
        currency: cur.code().into(),
        symbol: cur.symbol().into(),
        default_amount: chosen
            .map(|c| c.default_amount)
            .unwrap_or(Decimal::from(100_000)),
        code,
    }
}

async fn corridor_ctx(
    st: &AppState,
    code: &str,
) -> AppResult<(
    db::CorridorRow,
    Vec<domain::ProductSnapshot>,
    Option<Decimal>,
)> {
    let c = db::corridor(&st.pool, code)
        .await?
        .ok_or_else(|| AppError::DataUnavailable("Chưa có dữ liệu hành lang.".into()))?;
    let (products, _) = db::load_products(&st.pool, &c, Utc::now()).await?;
    let mid = db::latest_mid(&st.pool, &c.pair())
        .await?
        .filter(|m| {
            Utc::now() - m.captured_at <= chrono::Duration::hours(st.config.mid_stale_hours)
        })
        .map(|m| m.rate);
    Ok((c, products.into_iter().map(|p| p.snapshot).collect(), mid))
}

fn product_name(products: &[domain::ProductSnapshot], id: &str) -> String {
    products
        .iter()
        .find(|p| p.product_id == id)
        .map(|p| {
            format!(
                "{} · {} → {}",
                p.provider_name,
                pay_in_label(p.pay_in),
                payout_label(p.payout)
            )
        })
        .unwrap_or_else(|| "—".into())
}

fn fail_page(v: &Viewer, st: &AppState, e: AppError, back: &str) -> Response {
    message(
        v.nav(st, "tools"),
        e.status(),
        "Không xử lý được",
        &e.user_message(),
        back,
    )
}

// ---------------------------------------------------------------------------
// Trang tổng hợp công cụ
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "tools/hub.html")]
struct HubPage {
    nav: Nav,
}

async fn hub(State(st): State<AppState>, v: Viewer) -> Response {
    render(&HubPage {
        nav: v.nav(&st, "tools"),
    })
}

// ---------------------------------------------------------------------------
// F11 — Gộp đơn và gửi lẻ
// ---------------------------------------------------------------------------

struct BatchRow {
    label: String,
    amount_each: String,
    provider: String,
    receive_total: String,
    cost_total: String,
    saving: String,
    saving_positive: bool,
    best: bool,
}

#[derive(Template)]
#[template(path = "tools/batch.html")]
struct BatchPage {
    nav: Nav,
    cp: CorridorPick,
    total: String,
    months: String,
    rows: Vec<BatchRow>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct BatchQuery {
    corridor: Option<String>,
    total: Option<String>,
    months: Option<String>,
}

async fn batch(State(st): State<AppState>, v: Viewer, Query(q): Query<BatchQuery>) -> Response {
    let cp = pick(&st, &q.corridor).await;
    let total_raw = q
        .total
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| insights::format_int_vi(cp.default_amount * Decimal::from(12)));
    let months_raw = q.months.unwrap_or_else(|| "12".into());
    let res = async {
        let (c, products, mid) = corridor_ctx(&st, &cp.code).await?;
        let total = service::parse_amount(&total_raw, c.currency())?;
        let months: u32 = months_raw
            .trim()
            .parse()
            .ok()
            .filter(|m| (1..=24).contains(m))
            .ok_or_else(|| AppError::field("months", "RANGE", "Số tháng phải từ 1 đến 24."))?;
        let mut freqs: Vec<u32> = [months, months / 2, months / 3, months / 6, 1]
            .into_iter()
            .filter(|&f| f >= 1)
            .collect();
        freqs.dedup();
        let opts = quote_engine::batch_vs_single(total, &freqs, &products, mid);
        let best_total = opts
            .iter()
            .map(|o| o.total_receive_vnd)
            .max()
            .unwrap_or_default();
        Ok::<_, AppError>(
            opts.iter()
                .map(|o| BatchRow {
                    label: if o.transfers == 1 {
                        format!("Gửi 1 lần trong {months} tháng")
                    } else {
                        format!(
                            "{} lần ({} tháng/lần)",
                            o.transfers,
                            fmt_months(months, o.transfers)
                        )
                    },
                    amount_each: fmt::foreign(o.amount_each, c.currency()),
                    provider: o
                        .best_product_id
                        .as_deref()
                        .map(|id| product_name(&products, id))
                        .unwrap_or_else(|| "Không có kênh phù hợp".into()),
                    receive_total: fmt::vnd(o.total_receive_vnd),
                    cost_total: o.total_cost_vnd.map(fmt::vnd).unwrap_or_else(|| "—".into()),
                    saving_positive: o.saving_vs_baseline_vnd > Decimal::ZERO,
                    saving: if o.saving_vs_baseline_vnd.is_zero() {
                        "Phương án gốc".into()
                    } else {
                        format!(
                            "{}{}",
                            if o.saving_vs_baseline_vnd > Decimal::ZERO {
                                "+"
                            } else {
                                ""
                            },
                            fmt::vnd(o.saving_vs_baseline_vnd)
                        )
                    },
                    best: o.total_receive_vnd == best_total && !best_total.is_zero(),
                })
                .collect::<Vec<_>>(),
        )
    }
    .await;
    let (rows, error) = match res {
        Ok(r) => (r, None),
        Err(e) => (vec![], Some(e.user_message())),
    };
    render(&BatchPage {
        nav: v.nav(&st, "tools"),
        cp,
        total: total_raw,
        months: months_raw,
        rows,
        error,
    })
}

fn fmt_months(months: u32, n: u32) -> String {
    let m = Decimal::from(months) / Decimal::from(n.max(1));
    fmt::decimal_vi(m, if m.fract().is_zero() { 0 } else { 1 })
}

// ---------------------------------------------------------------------------
// F12 — Chia luồng
// ---------------------------------------------------------------------------

struct PartView {
    provider: String,
    amount: String,
    receive: String,
}

struct PlanView {
    title: String,
    parts: Vec<PartView>,
    total: String,
    gain: String,
    best: bool,
}

#[derive(Template)]
#[template(path = "tools/split.html")]
struct SplitPage {
    nav: Nav,
    cp: CorridorPick,
    amount: String,
    plans: Vec<PlanView>,
    single_missing: bool,
    suggest: Option<String>,
    computation: String,
    error: Option<String>,
}

#[derive(Deserialize)]
struct SplitQuery {
    corridor: Option<String>,
    amount: Option<String>,
}

async fn split(State(st): State<AppState>, v: Viewer, Query(q): Query<SplitQuery>) -> Response {
    let cp = pick(&st, &q.corridor).await;
    let amount_raw = q
        .amount
        .filter(|a| !a.trim().is_empty())
        .unwrap_or_else(|| insights::format_int_vi(cp.default_amount * Decimal::from(20)));
    let res = async {
        let (c, products, mid) = corridor_ctx(&st, &cp.code).await?;
        let amount = service::parse_amount(&amount_raw, c.currency())?;
        let cur = c.currency();
        let started = std::time::Instant::now();
        let ps = products.clone();
        let r = tokio::task::spawn_blocking(move || quote_engine::split_transfer(amount, &ps, mid, 3, 400)).await.map_err(|e| AppError::Internal(e.into()))?;
        let ms = started.elapsed().as_millis();
        let single_total = r.single_best.as_ref().map(|p| p.total_receive);
        let best_total = r.plans.iter().map(|p| p.total_receive).chain(single_total).max().unwrap_or_default();
        let to_view = |title: String, p: &quote_engine::SplitPlan| PlanView {
            title,
            parts: p.parts.iter().map(|x| PartView { provider: product_name(&products, &x.product_id), amount: fmt::foreign(x.amount, cur), receive: fmt::vnd(x.receive) }).collect(),
            total: fmt::vnd(p.total_receive),
            gain: match single_total {
                Some(s) if p.total_receive != s => format!("{}{} so với gửi 1 lần", if p.total_receive > s { "+" } else { "" }, fmt::vnd(p.total_receive - s)),
                Some(_) => "Phương án gốc".into(),
                None => "Không có kênh nào nhận được cả khoản trong 1 lần".into(),
            },
            best: p.total_receive == best_total,
        };
        let mut plans = Vec::new();
        if let Some(s) = &r.single_best {
            plans.push(to_view("Gửi 1 lần".into(), s));
        }
        for p in &r.plans {
            plans.push(to_view(format!("Chia {} phần", p.parts.len()), p));
        }
        let suggest = r.suggest_split.then(|| format!("Nên chia: người nhà nhận thêm {}. Hãy chuẩn bị giấy tờ chứng minh nguồn tiền cho từng giao dịch.", fmt::vnd(r.gain_vs_single)));
        Ok::<_, AppError>((plans, r.single_best.is_none(), suggest, format!("Tính trong {ms} ms · bước lưới {}", fmt::foreign(r.step, cur))))
    }
    .await;
    match res {
        Ok((plans, single_missing, suggest, computation)) => render(&SplitPage {
            nav: v.nav(&st, "tools"),
            cp,
            amount: amount_raw,
            plans,
            single_missing,
            suggest,
            computation,
            error: None,
        }),
        Err(e) => render(&SplitPage {
            nav: v.nav(&st, "tools"),
            cp,
            amount: amount_raw,
            plans: vec![],
            single_missing: false,
            suggest: None,
            computation: String::new(),
            error: Some(e.user_message()),
        }),
    }
}

// ---------------------------------------------------------------------------
// F20 — Quy đổi lương & tăng ca
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "tools/salary.html")]
struct SalaryPage {
    nav: Nav,
    cp: CorridorPick,
    f: SalaryQuery,
    result: Option<SalaryResult>,
    error: Option<String>,
}

struct SalaryResult {
    gross: String,
    gross_vnd: String,
    best: String,
    provider: String,
    lines: Vec<(String, String)>,
}

#[derive(Deserialize, Clone)]
struct SalaryQuery {
    #[serde(default)]
    corridor: Option<String>,
    #[serde(default = "d_base")]
    base: String,
    #[serde(default = "d_regular")]
    regular: String,
    #[serde(default)]
    ot: String,
    #[serde(default = "d_ot_mult")]
    ot_mult: String,
    #[serde(default)]
    night: String,
    #[serde(default = "d_night_mult")]
    night_mult: String,
    #[serde(default)]
    holiday: String,
    #[serde(default = "d_holiday_mult")]
    holiday_mult: String,
    #[serde(default)]
    bonus: String,
}

fn d_base() -> String {
    "1.200".into()
}
fn d_regular() -> String {
    "160".into()
}
fn d_ot_mult() -> String {
    "1,25".into()
}
fn d_night_mult() -> String {
    "1,5".into()
}
fn d_holiday_mult() -> String {
    "1,35".into()
}

fn num(name: &str, s: &str) -> AppResult<Decimal> {
    if s.trim().is_empty() {
        return Ok(Decimal::ZERO);
    }
    let d = service::parse_vi_decimal(s)
        .ok_or_else(|| AppError::field(name, "FORMAT", &format!("{name}: số không hợp lệ")))?;
    if d < Decimal::ZERO || d > Decimal::from(100_000_000) {
        return Err(AppError::field(
            name,
            "RANGE",
            &format!("{name}: ngoài khoảng cho phép"),
        ));
    }
    Ok(d)
}

async fn salary(State(st): State<AppState>, v: Viewer, Query(f): Query<SalaryQuery>) -> Response {
    let cp = pick(&st, &f.corridor).await;
    let res = async {
        let (c, products, mid) = corridor_ctx(&st, &cp.code).await?;
        let cur = c.currency();
        let base = num("Lương giờ", &f.base)?;
        let regular = num("Giờ thường", &f.regular)?;
        let lines = [
            (
                "Tăng ca thường",
                num("Giờ tăng ca", &f.ot)?,
                num("Hệ số tăng ca", &f.ot_mult)?,
            ),
            (
                "Làm đêm",
                num("Giờ làm đêm", &f.night)?,
                num("Hệ số làm đêm", &f.night_mult)?,
            ),
            (
                "Ngày nghỉ",
                num("Giờ ngày nghỉ", &f.holiday)?,
                num("Hệ số ngày nghỉ", &f.holiday_mult)?,
            ),
        ];
        let bonus = num("Thưởng", &f.bonus)?;
        let ot: Vec<OvertimeLine> = lines
            .iter()
            .map(|(_, h, m)| OvertimeLine {
                multiplier: *m,
                hours: *h,
            })
            .collect();
        let gross = cur.floor(quote_engine::gross_pay(base, regular, &ot, bonus));
        let input = quote_engine::CompareInput {
            mode: quote_engine::Mode::Send,
            amount: gross,
            apply_promos: false,
        };
        let best = quote_engine::compare(&input, &products, mid)
            .into_iter()
            .find(|q| q.eligible);
        let mut detail = vec![(
            "Lương giờ thường".to_string(),
            fmt::foreign(cur.floor(base * regular), cur),
        )];
        for (label, h, m) in lines.iter().filter(|(_, h, _)| !h.is_zero()) {
            detail.push((
                format!(
                    "{label} ({} giờ × {})",
                    fmt::decimal_vi(*h, 1),
                    fmt::decimal_vi(*m, 2)
                ),
                fmt::foreign(cur.floor(base * h * m), cur),
            ));
        }
        if !bonus.is_zero() {
            detail.push(("Thưởng".into(), fmt::foreign(bonus, cur)));
        }
        Ok::<_, AppError>(SalaryResult {
            gross: fmt::foreign(gross, cur),
            gross_vnd: mid
                .map(|m| fmt::vnd((gross * m).floor()))
                .unwrap_or_else(|| "—".into()),
            best: best
                .as_ref()
                .map(|q| fmt::vnd(q.receive_amount))
                .unwrap_or_else(|| "—".into()),
            provider: best
                .as_ref()
                .map(|q| product_name(&products, &q.product_id))
                .unwrap_or_else(|| "Không có kênh phù hợp".into()),
            lines: detail,
        })
    }
    .await;
    let (result, error) = match res {
        Ok(r) => (Some(r), None),
        Err(e) => (None, Some(e.user_message())),
    };
    render(&SalaryPage {
        nav: v.nav(&st, "tools"),
        cp,
        f,
        result,
        error,
    })
}

// ---------------------------------------------------------------------------
// Mở lại so sánh & phiếu gửi người nhà (F13)
// ---------------------------------------------------------------------------

async fn load_request(st: &AppState, id: Uuid) -> AppResult<CompareRequest> {
    let row: Option<(String, String, Decimal, sqlx::types::Json<Filters>, bool)> = sqlx::query_as(
        "select corridor_code, mode, amount, filters, apply_promos from comparisons where id = $1",
    )
    .bind(id)
    .fetch_optional(&st.pool)
    .await?;
    let (corridor, mode, amount, filters, apply_promos) =
        row.ok_or_else(|| AppError::NotFound("lượt so sánh".into()))?;
    Ok(CompareRequest {
        corridor,
        mode: db::parse_enum(&mode).unwrap_or_default(),
        amount: amount.normalize().to_string(),
        filters: filters.0,
        apply_promos,
    })
}

/// `/c/{id}`: mở lại lượt so sánh với dữ liệu mới nhất (FR-CARD-003).
async fn reopen(State(st): State<AppState>, v: Viewer, Path(id): Path<Uuid>) -> Response {
    match load_request(&st, id).await {
        Ok(r) => {
            let mut qs = format!(
                "/so-sanh?corridor={}&mode={}&amount={}",
                r.corridor,
                db::enum_str(&r.mode),
                r.amount
            );
            for x in &r.filters.pay_in {
                qs.push_str(&format!("&pay_in={}", db::enum_str(x)));
            }
            for x in &r.filters.payout {
                qs.push_str(&format!("&payout={}", db::enum_str(x)));
            }
            for x in &r.filters.speed {
                qs.push_str(&format!("&speed={}", db::enum_str(x)));
            }
            if r.apply_promos {
                qs.push_str("&promos=on");
            }
            Redirect::to(&qs).into_response()
        }
        Err(e) => fail_page(&v, &st, e, "/"),
    }
}

#[derive(Deserialize)]
struct CardQuery {
    product: String,
    #[serde(default)]
    label: String,
}

async fn card_data(st: &AppState, id: Uuid, product: &str, label: &str) -> AppResult<CardData> {
    let mut req = load_request(st, id).await?;
    req.filters = Filters::default();
    let resp = service::compare(st, &req, Utc::now(), false).await?;
    let cur = resp.source_currency;
    let eligible: Vec<&QuoteDto> = resp.results.iter().filter(|r| r.eligible).collect();
    let q = eligible
        .iter()
        .find(|r| r.product_id == product)
        .ok_or_else(|| AppError::NotFound("kênh trong lượt so sánh".into()))?;
    // So với hãng khác, không so với cách gửi khác của chính hãng này.
    let slug = &q.provider.slug;
    let second = eligible.iter().find(|r| r.provider.slug != *slug);
    let base = st.config.public_base_url.clone().unwrap_or_default();
    Ok(CardData {
        sent: fmt::foreign(q.pay_amount, cur),
        recipient_label: label.chars().take(30).collect(),
        receive: fmt::vnd(q.receive_amount),
        provider: q.provider.name.clone(),
        pay_in: pay_in_label(q.pay_in_method).to_string(),
        payout: payout_label(q.payout_method).to_string(),
        fee: fmt::foreign(q.fee, cur),
        rate: fmt::rate(q.rate),
        eta: format!("trước {}", fmt::when(q.eta.latest, eta::VN_TZ)),
        vs_second: second
            .filter(|s| q.receive_amount > s.receive_amount)
            .map(|s| {
                format!(
                    "Nhiều hơn hãng tiếp theo: {}",
                    fmt::vnd(q.receive_amount - s.receive_amount)
                )
            }),
        url: format!("{base}/c/{id}"),
    })
}

#[derive(Template)]
#[template(path = "tools/card.html")]
struct CardPage {
    nav: Nav,
    id: Uuid,
    product: String,
    label: String,
    d: CardData,
    img_url: String,
}

async fn card_page(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Query(q): Query<CardQuery>,
) -> Response {
    match card_data(&st, id, &q.product, &q.label).await {
        Ok(d) => {
            let img_url = format!(
                "/c/{id}/card.png?product={}&label={}",
                crate::auth::urlencode(&q.product),
                crate::auth::urlencode(&q.label)
            );
            render(&CardPage {
                nav: v.nav(&st, "compare"),
                id,
                product: q.product,
                label: q.label,
                d,
                img_url,
            })
        }
        Err(e) => fail_page(&v, &st, e, &format!("/c/{id}")),
    }
}

async fn card_png(
    State(st): State<AppState>,
    Path(id): Path<Uuid>,
    Query(q): Query<CardQuery>,
) -> Response {
    // FR-CARD-003: phiếu là ảnh chụp tại lần vẽ đầu, cache trên đĩa 30 ngày.
    let cache_path = card::cache_path(&st.config.card_cache_dir, id, &q.product, &q.label);
    let cached = {
        let p = cache_path.clone();
        tokio::task::spawn_blocking(move || card::read_cached(&p))
            .await
            .ok()
            .flatten()
    };
    let res = match cached {
        Some(png) => Ok(png),
        None => {
            async {
                let d = card_data(&st, id, &q.product, &q.label).await?;
                let dir = st.config.font_dir.clone();
                tokio::task::spawn_blocking(move || {
                    let png = card::render_png(&d, &dir)?;
                    card::write_cached(&cache_path, &png);
                    Ok::<_, anyhow::Error>(png)
                })
                .await
                .map_err(|e| AppError::Internal(e.into()))?
                .map_err(AppError::Internal)
            }
            .await
        }
    };
    match res {
        Ok(png) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (header::CACHE_CONTROL, "public, max-age=300"),
            ],
            png,
        )
            .into_response(),
        Err(e) => (e.status(), e.user_message()).into_response(),
    }
}

// ---------------------------------------------------------------------------
// Báo sai giá (UC-07)
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "tools/report.html")]
struct ReportPage {
    nav: Nav,
    product: String,
    cid: String,
    product_name: String,
    reasons: Vec<Opt>,
    done: bool,
    error: Option<String>,
}

#[derive(Deserialize)]
struct ReportQuery {
    product: Uuid,
    cid: Option<String>,
}

const REASONS: &[(&str, &str)] = &[
    ("RATE_DIFFERENT", "Tỷ giá khác"),
    ("FEE_DIFFERENT", "Phí khác"),
    ("METHOD_UNAVAILABLE", "Không còn hỗ trợ phương thức này"),
    ("OTHER", "Lý do khác"),
];

async fn product_label(st: &AppState, id: Uuid) -> AppResult<String> {
    let row: Option<(String, String, String)> =
        sqlx::query_as("select pv.name, p.pay_in, p.payout from products p join providers pv on pv.id = p.provider_id where p.id = $1").bind(id).fetch_optional(&st.pool).await?;
    let (name, pi, po) = row.ok_or_else(|| AppError::NotFound("kênh".into()))?;
    Ok(format!(
        "{name} · {} → {}",
        db::parse_enum(&pi).map(pay_in_label).unwrap_or("?"),
        db::parse_enum(&po).map(payout_label).unwrap_or("?")
    ))
}

async fn report_form(
    State(st): State<AppState>,
    v: Viewer,
    Query(q): Query<ReportQuery>,
) -> Response {
    match product_label(&st, q.product).await {
        Ok(name) => render(&ReportPage {
            nav: v.nav(&st, "compare"),
            product: q.product.to_string(),
            cid: q.cid.unwrap_or_default(),
            product_name: name,
            reasons: crate::views::opts(REASONS, "RATE_DIFFERENT"),
            done: false,
            error: None,
        }),
        Err(e) => fail_page(&v, &st, e, "/"),
    }
}

#[derive(Deserialize)]
struct ReportForm {
    csrf: String,
    product: Uuid,
    #[serde(default)]
    cid: String,
    reason: String,
    #[serde(default)]
    observed_rate: String,
    #[serde(default)]
    observed_fee: String,
    #[serde(default)]
    note: String,
}

async fn report_submit(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<ReportForm>,
) -> Response {
    let name = match product_label(&st, f.product).await {
        Ok(n) => n,
        Err(e) => return fail_page(&v, &st, e, "/"),
    };
    let res = async {
        v.check_csrf(&f.csrf)?;
        if !REASONS.iter().any(|(k, _)| *k == f.reason) {
            return Err(AppError::field("reason", "ENUM", "Lý do không hợp lệ."));
        }
        let rate = crate::admin::dec_opt("Tỷ giá", &f.observed_rate)?;
        let fee = crate::admin::dec_opt("Phí", &f.observed_fee)?;
        let cid = Uuid::parse_str(&f.cid).ok();
        sqlx::query("insert into price_reports (product_id, comparison_id, reason, observed_rate, observed_fee, note) values ($1, $2, $3, $4, $5, $6)")
            .bind(f.product)
            .bind(cid)
            .bind(&f.reason)
            .bind(rate)
            .bind(fee)
            .bind(f.note.chars().take(500).collect::<String>())
            .execute(&st.pool)
            .await?;
        // BR-21: ≥ 3 báo cáo trong 1 giờ → gắn nhãn "Đang kiểm tra lại".
        let flagged = sqlx::query(
            "update products set under_review = true where id = $1 and not under_review
             and (select count(*) from price_reports where product_id = $1 and status = 'OPEN' and created_at > now() - interval '1 hour') >= 3",
        )
        .bind(f.product)
        .execute(&st.pool)
        .await?;
        if flagged.rows_affected() > 0 {
            st.compare_cache.bump();
        }
        Ok(())
    }
    .await;
    let (done, error) = match res {
        Ok(()) => (true, None),
        Err(e) => (false, Some(e.user_message())),
    };
    let mut resp = render(&ReportPage {
        nav: v.nav(&st, "compare"),
        product: f.product.to_string(),
        cid: f.cid,
        product_name: name,
        reasons: crate::views::opts(REASONS, &f.reason),
        done,
        error,
    });
    if !done {
        *resp.status_mut() = StatusCode::UNPROCESSABLE_ENTITY;
    }
    resp
}

// ---------------------------------------------------------------------------
// Phương pháp tính
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "method.html")]
struct MethodPage {
    nav: Nav,
}

async fn method_page(State(st): State<AppState>, v: Viewer) -> Response {
    render(&MethodPage {
        nav: v.nav(&st, "compare"),
    })
}
