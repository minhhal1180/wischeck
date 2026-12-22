//! JSON API `/api/v1` (04-API §3). Handler mỏng: chỉ đọc tham số rồi gọi service.

use crate::db;
use crate::dto::*;
use crate::error::{AppError, AppResult};
use crate::service;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use quote_engine::{gross_pay, OvertimeLine};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/corridors", get(corridors))
        .route("/providers", get(providers))
        .route("/providers/{slug}", get(provider))
        .route("/quotes/compare", post(compare))
        .route("/rates/mid", get(mid))
        .route("/rates/mid/history", get(history))
        .route("/rates/trend", get(trend))
        .route("/tools/batch-vs-single", post(batch))
        .route("/tools/split-transfer", post(split))
        .route("/tools/salary-convert", post(salary))
        .route("/out/{product_id}", get(click_out))
}

#[derive(Serialize)]
struct DataList<T> {
    data: Vec<T>,
}

#[derive(Serialize)]
struct CorridorDto {
    code: String,
    source_country: String,
    source_currency: String,
    target_currency: String,
    default_amount: Decimal,
}

async fn corridors(State(st): State<AppState>) -> AppResult<Json<DataList<CorridorDto>>> {
    let data = db::corridors(&st.pool)
        .await?
        .into_iter()
        .map(|c| CorridorDto {
            code: c.code,
            source_country: c.source_country,
            source_currency: c.source_currency,
            target_currency: c.target_currency,
            default_amount: c.default_amount,
        })
        .collect();
    Ok(Json(DataList { data }))
}

#[derive(Deserialize)]
struct CorridorQuery {
    corridor: Option<String>,
}

async fn providers(
    State(st): State<AppState>,
    Query(q): Query<CorridorQuery>,
) -> AppResult<Json<DataList<db::ProviderRow>>> {
    Ok(Json(DataList {
        data: db::providers(&st.pool, q.corridor.as_deref()).await?,
    }))
}

#[derive(Serialize)]
struct ProviderDetail {
    #[serde(flatten)]
    provider: db::ProviderRow,
    licenses: Vec<db::LicenseRow>,
    licensed: bool,
}

async fn provider(
    State(st): State<AppState>,
    Path(slug): Path<String>,
) -> AppResult<Json<ProviderDetail>> {
    let p = db::provider(&st.pool, &slug)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("nhà cung cấp {slug}")))?;
    let licenses = db::licenses(&st.pool, p.id).await?;
    let licensed = licenses.iter().any(|l| l.status == "VERIFIED");
    if !licensed {
        // BR-02: nhà cung cấp chưa có giấy phép kiểm chứng không có trang hồ sơ công khai.
        return Err(AppError::NotFound(format!("nhà cung cấp {slug}")));
    }
    Ok(Json(ProviderDetail {
        provider: p,
        licenses,
        licensed,
    }))
}

async fn compare(
    State(st): State<AppState>,
    Json(req): Json<CompareRequest>,
) -> AppResult<Json<CompareResponse>> {
    let resp = service::compare(&st, &req, Utc::now(), true).await?;
    if resp.results.iter().all(|r| !r.eligible) && resp.hidden_count == 0 {
        return Err(AppError::DataUnavailable(
            "Chưa có kênh nào có dữ liệu cho hành lang này.".into(),
        ));
    }
    Ok(Json(resp))
}

#[derive(Deserialize)]
struct PairQuery {
    pair: String,
    range: Option<String>,
    window: Option<String>,
}

async fn mid(
    State(st): State<AppState>,
    Query(q): Query<PairQuery>,
) -> AppResult<Json<MidRateDto>> {
    let m = db::latest_mid(&st.pool, &q.pair)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("tỷ giá {}", q.pair)))?;
    let stale = Utc::now() - m.captured_at > chrono::Duration::hours(st.config.mid_stale_hours);
    Ok(Json(MidRateDto {
        pair: q.pair,
        rate: m.rate,
        source: m.source,
        captured_at: m.captured_at,
        stale,
    }))
}

async fn history(State(st): State<AppState>, Query(q): Query<PairQuery>) -> AppResult<Response> {
    let h = service::rate_history(
        &st,
        &q.pair,
        q.range.as_deref().unwrap_or("30d"),
        Utc::now(),
    )
    .await?;
    Ok(([(header::CACHE_CONTROL, "public, max-age=60")], Json(h)).into_response())
}

#[derive(Serialize)]
struct TrendDto {
    pair: String,
    window: String,
    label: Option<insights::TrendLabel>,
    reason: Option<&'static str>,
    percentile: Option<Decimal>,
    deviation_pct: Option<Decimal>,
    headline: Option<String>,
    disclaimer: &'static str,
}

async fn trend(
    State(st): State<AppState>,
    Query(q): Query<PairQuery>,
) -> AppResult<Json<TrendDto>> {
    let window = q.window.unwrap_or_else(|| "30d".into());
    let days = match window.as_str() {
        "30d" => 30,
        "90d" => 90,
        _ => {
            return Err(AppError::field(
                "window",
                "ENUM",
                "window phải là 30d hoặc 90d.",
            ))
        }
    };
    let t = service::trend(&st, &q.pair, days, Utc::now()).await?;
    Ok(Json(TrendDto {
        pair: q.pair,
        window,
        reason: if t.is_none() {
            Some("INSUFFICIENT_DATA")
        } else {
            None
        },
        label: t.as_ref().map(|t| t.label),
        percentile: t.as_ref().map(|t| t.percentile),
        deviation_pct: t.as_ref().map(|t| t.deviation_pct),
        headline: t.map(|t| t.headline_vi),
        disclaimer: insights::DISCLAIMER_VI,
    }))
}

async fn load_corridor_products(
    st: &AppState,
    code: &str,
) -> AppResult<(
    db::CorridorRow,
    Vec<domain::ProductSnapshot>,
    Option<Decimal>,
)> {
    let c = db::corridor(&st.pool, code)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("hành lang {code}")))?;
    let (products, _) = db::load_products(&st.pool, &c, Utc::now()).await?;
    let mid = db::latest_mid(&st.pool, &c.pair()).await?.map(|m| m.rate);
    Ok((c, products.into_iter().map(|p| p.snapshot).collect(), mid))
}

#[derive(Deserialize)]
struct BatchReq {
    corridor: String,
    total_amount: String,
    #[serde(default = "default_freq")]
    frequencies: Vec<u32>,
}

fn default_freq() -> Vec<u32> {
    vec![12, 6, 4]
}

async fn batch(State(st): State<AppState>, Json(r): Json<BatchReq>) -> AppResult<Response> {
    let (c, products, mid) = load_corridor_products(&st, &r.corridor).await?;
    let total = service::parse_amount(&r.total_amount, c.currency())?;
    if r.frequencies.is_empty()
        || r.frequencies.len() > 12
        || r.frequencies.iter().any(|&f| f == 0 || f > 365)
    {
        return Err(AppError::field(
            "frequencies",
            "RANGE",
            "frequencies phải có 1–12 giá trị trong khoảng 1–365.",
        ));
    }
    let options = quote_engine::batch_vs_single(total, &r.frequencies, &products, mid);
    Ok(Json(serde_json::json!({
        "assumption": "Tỷ giá không đổi trong suốt kỳ",
        "options": options,
        "warnings": ["Gửi thưa hơn nghĩa là người nhà nhận tiền thưa hơn và bạn chịu rủi ro tỷ giá trong thời gian giữ tiền."]
    }))
    .into_response())
}

#[derive(Deserialize)]
struct SplitReq {
    corridor: String,
    amount: String,
    #[serde(default = "three")]
    max_parts: usize,
}

fn three() -> usize {
    3
}

async fn split(State(st): State<AppState>, Json(r): Json<SplitReq>) -> AppResult<Response> {
    let (c, products, mid) = load_corridor_products(&st, &r.corridor).await?;
    let amount = service::parse_amount(&r.amount, c.currency())?;
    let started = std::time::Instant::now();
    let res = tokio::task::spawn_blocking(move || {
        quote_engine::split_transfer(amount, &products, mid, r.max_parts, 400)
    })
    .await
    .map_err(|e| AppError::Internal(e.into()))?;
    Ok(Json(serde_json::json!({
        "result": res,
        "computation_ms": started.elapsed().as_millis(),
        "warnings": ["Chuẩn bị giấy tờ chứng minh nguồn tiền cho từng giao dịch.", "Không chia nhỏ giao dịch nhằm né quy định báo cáo."]
    }))
    .into_response())
}

#[derive(Deserialize)]
struct OtReq {
    multiplier: String,
    hours: String,
}

#[derive(Deserialize)]
struct SalaryReq {
    corridor: String,
    base_hourly: String,
    regular_hours: String,
    #[serde(default)]
    overtime: Vec<OtReq>,
    #[serde(default)]
    bonus: Option<String>,
}

fn dec(field: &str, s: &str) -> AppResult<Decimal> {
    s.trim()
        .replace(',', ".")
        .parse::<Decimal>()
        .map_err(|_| AppError::field(field, "FORMAT", "Giá trị số không hợp lệ."))
}

async fn salary(State(st): State<AppState>, Json(r): Json<SalaryReq>) -> AppResult<Response> {
    let (_, products, mid) = load_corridor_products(&st, &r.corridor).await?;
    let ot = r
        .overtime
        .iter()
        .map(|o| {
            Ok(OvertimeLine {
                multiplier: dec("overtime.multiplier", &o.multiplier)?,
                hours: dec("overtime.hours", &o.hours)?,
            })
        })
        .collect::<AppResult<Vec<_>>>()?;
    let bonus = r
        .bonus
        .as_deref()
        .map(|b| dec("bonus", b))
        .transpose()?
        .unwrap_or_default();
    let gross = gross_pay(
        dec("base_hourly", &r.base_hourly)?,
        dec("regular_hours", &r.regular_hours)?,
        &ot,
        bonus,
    );
    let input = quote_engine::CompareInput {
        mode: quote_engine::Mode::Send,
        amount: gross,
        apply_promos: false,
    };
    let best = quote_engine::compare(&input, &products, mid)
        .into_iter()
        .find(|q| q.eligible);
    Ok(Json(serde_json::json!({
        "gross": gross,
        "gross_vnd_mid": mid.map(|m| (gross * m).floor()),
        "best_receive_vnd": best.as_ref().map(|q| q.receive_amount),
        "best_product_id": best.map(|q| q.product_id),
        "note": "Số tiền trước thuế và bảo hiểm, chỉ mang tính tham khảo."
    }))
    .into_response())
}

#[derive(Deserialize)]
pub struct OutQuery {
    pub cid: Option<Uuid>,
}

/// Click-out (FR-CAL-009): ghi nhận rồi chuyển hướng 302. Không truyền dữ liệu cá nhân (BR-20).
pub async fn click_out(
    State(st): State<AppState>,
    Path(product_id): Path<Uuid>,
    Query(q): Query<OutQuery>,
) -> AppResult<Response> {
    match db::click_out(&st.pool, product_id, q.cid).await? {
        Some(url) if url.starts_with("https://") || url.starts_with("http://") => {
            Ok((StatusCode::FOUND, [(header::LOCATION, url)]).into_response())
        }
        Some(_) => Ok((StatusCode::OK, "Nhà cung cấp chưa có website.").into_response()),
        None => Err(AppError::NotFound("sản phẩm".into())),
    }
}
