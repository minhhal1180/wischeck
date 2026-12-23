//! Truy cập PostgreSQL (sqlx). Truy vấn tham số hóa; không nối chuỗi SQL từ dữ liệu người dùng.

use chrono::{DateTime, NaiveDate, Utc};
use domain::{
    Currency, FeeMode, FeeSchedule, FeeTier, Limits, PayInMethod, PayoutMethod, ProductSnapshot,
    Promo, PromoKind, RateSource, RateTier, VndRounding,
};
use rust_decimal::Decimal;
use serde::de::DeserializeOwned;
use sqlx::types::Json;
use sqlx::{FromRow, PgPool};
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Đọc enum serde (SCREAMING_SNAKE_CASE) từ chuỗi lưu trong CSDL.
pub fn parse_enum<T: DeserializeOwned>(s: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(s.to_string())).ok()
}

pub fn enum_str<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

#[derive(Debug, Clone, FromRow)]
pub struct CorridorRow {
    pub code: String,
    pub source_country: String,
    pub source_currency: String,
    pub target_currency: String,
    pub default_amount: Decimal,
}

impl CorridorRow {
    pub fn currency(&self) -> Currency {
        Currency::parse(&self.source_currency).unwrap_or(Currency::JPY)
    }
    pub fn pair(&self) -> String {
        format!("{}-{}", self.source_currency, self.target_currency)
    }
}

pub async fn corridors(pool: &PgPool) -> sqlx::Result<Vec<CorridorRow>> {
    sqlx::query_as::<_, CorridorRow>(
        "select code, source_country, source_currency, target_currency, source_tz, default_amount
         from corridors where status = 'ACTIVE' order by sort_order, code",
    )
    .fetch_all(pool)
    .await
}

pub async fn corridor(pool: &PgPool, code: &str) -> sqlx::Result<Option<CorridorRow>> {
    sqlx::query_as::<_, CorridorRow>(
        "select code, source_country, source_currency, target_currency, source_tz, default_amount
         from corridors where code = $1 and status = 'ACTIVE'",
    )
    .bind(code)
    .fetch_optional(pool)
    .await
}

#[derive(Debug, Clone, FromRow)]
struct ProductRow {
    id: Uuid,
    provider_slug: String,
    provider_name: String,
    provider_logo: String,
    pay_in: String,
    payout: String,
    fee_mode: String,
    payout_fee_vnd: Decimal,
    limit_min: Decimal,
    limit_max: Option<Decimal>,
    vnd_rounding: String,
    schedule: Json<eta::ProductSchedule>,
    cash_payin_info: String,
    notice: String,
    under_review: bool,
    tiers: Option<Json<Vec<FeeTier>>>,
    rates: Option<Json<Vec<RateTier>>>,
    rate_captured_at: Option<DateTime<Utc>>,
    rate_source: Option<String>,
    licensed: bool,
}

/// Sản phẩm đã sẵn sàng tính toán, kèm thông tin hiển thị.
#[derive(Debug, Clone)]
pub struct LoadedProduct {
    pub snapshot: ProductSnapshot,
    pub schedule: eta::ProductSchedule,
    pub cash_payin_info: String,
    pub notice: String,
    pub under_review: bool,
    pub licensed: bool,
    pub logo_url: Option<String>,
}

/// Lý do một sản phẩm không vào được danh sách tính toán.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkipReason {
    Unlicensed,
    NoFeeSchedule,
    NoRate,
    BadData,
}

/// Nạp mọi sản phẩm đang hoạt động của hành lang: biểu phí hiệu lực, bậc tỷ giá mới nhất,
/// trạng thái giấy phép (BR-02) và ưu đãi đang chạy.
pub async fn load_products(
    pool: &PgPool,
    c: &CorridorRow,
    now: DateTime<Utc>,
) -> sqlx::Result<(Vec<LoadedProduct>, Vec<(String, SkipReason)>)> {
    let rows = sqlx::query_as::<_, ProductRow>(
        r#"
        select p.id, pv.slug as provider_slug, pv.name as provider_name, pv.logo_url as provider_logo, p.pay_in, p.payout, p.fee_mode,
               p.payout_fee_vnd, p.limit_min, p.limit_max, p.vnd_rounding, p.schedule, p.cash_payin_info, p.notice,
               p.under_review,
               fs.tiers, r.rates, r.captured_at as rate_captured_at, r.source as rate_source,
               exists (select 1 from licenses l
                       where l.provider_id = pv.id and l.status = 'VERIFIED' and l.country = $2
                         and (l.expires_at is null or l.expires_at >= ($3 at time zone 'UTC')::date)) as licensed
        from products p
        join providers pv on pv.id = p.provider_id
        left join lateral (
            select f.tiers from fee_schedules f
            where f.product_id = p.id and f.valid_from <= $3
            order by f.valid_from desc, f.version desc limit 1
        ) fs on true
        left join lateral (
            select max(x.captured_at) as captured_at,
                   min(x.source) as source,
                   json_agg(json_build_object('min_amount', x.min_amount::text, 'rate', x.rate::text) order by x.min_amount) as rates
            from provider_rates x
            where x.product_id = p.id and x.status = 'PUBLISHED'
              and x.captured_at = (select max(y.captured_at) from provider_rates y
                                   where y.product_id = p.id and y.status = 'PUBLISHED' and y.captured_at <= $3)
        ) r on true
        where p.corridor_code = $1 and p.status = 'ACTIVE' and pv.status = 'ACTIVE'
        order by pv.slug, p.id
        "#,
    )
    .bind(&c.code)
    .bind(&c.source_country)
    .bind(now)
    .fetch_all(pool)
    .await?;

    let promos = load_promos(pool, &c.code, now).await?;
    let cur = c.currency();
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    for r in rows {
        let label = format!("{} ({})", r.provider_name, r.id);
        if !r.licensed {
            skipped.push((label, SkipReason::Unlicensed));
            continue;
        }
        let Some(Json(tiers)) = r.tiers else {
            skipped.push((label, SkipReason::NoFeeSchedule));
            continue;
        };
        let (Some(Json(rates)), Some(captured)) = (r.rates, r.rate_captured_at) else {
            skipped.push((label, SkipReason::NoRate));
            continue;
        };
        let (Some(pay_in), Some(payout), Some(fee_mode), Some(vnd_rounding), Some(rate_source)) = (
            parse_enum::<PayInMethod>(&r.pay_in),
            parse_enum::<PayoutMethod>(&r.payout),
            parse_enum::<FeeMode>(&r.fee_mode),
            parse_enum::<VndRounding>(&r.vnd_rounding),
            r.rate_source.as_deref().and_then(parse_enum::<RateSource>),
        ) else {
            skipped.push((label, SkipReason::BadData));
            continue;
        };
        out.push(LoadedProduct {
            snapshot: ProductSnapshot {
                product_id: r.id.to_string(),
                provider_slug: r.provider_slug,
                provider_name: r.provider_name,
                source_currency: cur,
                pay_in,
                payout,
                fee_mode,
                fees: FeeSchedule {
                    tiers,
                    payout_fee_vnd: r.payout_fee_vnd,
                },
                rates,
                limits: Limits {
                    min: r.limit_min,
                    max: r.limit_max,
                },
                vnd_rounding,
                rate_source,
                rate_captured_at: captured,
                promos: promos.get(&r.id).cloned().unwrap_or_default(),
            },
            schedule: r.schedule.0,
            cash_payin_info: r.cash_payin_info,
            notice: r.notice,
            under_review: r.under_review,
            licensed: r.licensed,
            logo_url: (!r.provider_logo.is_empty()).then_some(r.provider_logo),
        });
    }
    Ok((out, skipped))
}

#[derive(FromRow)]
struct PromoRow {
    id: Uuid,
    product_id: Uuid,
    title: String,
    kind: String,
    value: Decimal,
    new_customer_only: bool,
    min_amount: Decimal,
    max_amount: Option<Decimal>,
}

/// Các cặp (cách nộp, cách nhận) đang có hãng công bố giá trên một hành lang, dùng cho bộ lọc.
pub async fn corridor_methods(
    pool: &PgPool,
    corridor: &str,
) -> sqlx::Result<Vec<(String, String)>> {
    sqlx::query_as(
        "select distinct p.pay_in, p.payout from products p join providers pv on pv.id = p.provider_id
         where p.corridor_code = $1 and p.status = 'ACTIVE' and pv.status = 'ACTIVE'",
    )
    .bind(corridor)
    .fetch_all(pool)
    .await
}

async fn load_promos(
    pool: &PgPool,
    corridor: &str,
    now: DateTime<Utc>,
) -> sqlx::Result<HashMap<Uuid, Vec<Promo>>> {
    let rows = sqlx::query_as::<_, PromoRow>(
        "select pr.id, pr.product_id, pr.title, pr.kind, pr.value, pr.new_customer_only, pr.min_amount, pr.max_amount
         from promos pr join products p on p.id = pr.product_id
         where p.corridor_code = $1 and pr.status = 'ACTIVE' and pr.starts_at <= $2 and pr.ends_at > $2",
    )
    .bind(corridor)
    .bind(now)
    .fetch_all(pool)
    .await?;
    let mut map: HashMap<Uuid, Vec<Promo>> = HashMap::new();
    for r in rows {
        let Some(kind) = parse_enum::<PromoKind>(&r.kind) else {
            continue;
        };
        map.entry(r.product_id).or_default().push(Promo {
            id: r.id.to_string(),
            title: r.title,
            kind,
            value: r.value,
            new_customer_only: r.new_customer_only,
            min_amount: r.min_amount,
            max_amount: r.max_amount,
        });
    }
    Ok(map)
}

#[derive(Debug, Clone, FromRow)]
pub struct MidRate {
    pub rate: Decimal,
    pub captured_at: DateTime<Utc>,
    pub source: String,
}

pub async fn latest_mid(pool: &PgPool, pair: &str) -> sqlx::Result<Option<MidRate>> {
    sqlx::query_as::<_, MidRate>("select rate, captured_at, source from mid_rates where pair = $1 order by captured_at desc limit 1")
        .bind(pair)
        .fetch_optional(pool)
        .await
}

#[derive(Debug, Clone, FromRow)]
pub struct BankRateRow {
    pub bank: String,
    pub buy_transfer: Decimal,
    pub captured_at: DateTime<Utc>,
}

/// Tỷ giá mua chuyển khoản mới nhất của ngân hàng tham khảo, nếu không cũ hơn `since`.
pub async fn latest_bank_rate(
    pool: &PgPool,
    currency: &str,
    since: DateTime<Utc>,
) -> sqlx::Result<Option<BankRateRow>> {
    sqlx::query_as::<_, BankRateRow>(
        "select bank, buy_transfer, captured_at from bank_rates
         where currency = $1 and captured_at >= $2 order by captured_at desc limit 1",
    )
    .bind(currency)
    .bind(since)
    .fetch_optional(pool)
    .await
}

#[derive(Debug, Clone, FromRow)]
pub struct DailyRate {
    pub day: NaiveDate,
    pub rate: Decimal,
}

/// Giá đóng cửa theo ngày (giờ VN) trong `days` ngày gần nhất, tính tới `until` (bao gồm).
pub async fn daily_mid(
    pool: &PgPool,
    pair: &str,
    until: NaiveDate,
    days: i64,
) -> sqlx::Result<Vec<DailyRate>> {
    sqlx::query_as::<_, DailyRate>("select day, rate from mid_rates_1d where pair = $1 and day > $2::date - $3::int and day <= $2 order by day")
        .bind(pair)
        .bind(until)
        .bind(i32::try_from(days).unwrap_or(30))
        .fetch_all(pool)
        .await
}

pub async fn insert_mid(
    pool: &PgPool,
    pair: &str,
    captured_at: DateTime<Utc>,
    rate: Decimal,
    source: &str,
) -> sqlx::Result<bool> {
    let r = sqlx::query("insert into mid_rates (pair, captured_at, rate, source) values ($1, $2, $3, $4) on conflict do nothing")
        .bind(pair)
        .bind(captured_at)
        .bind(rate)
        .bind(source)
        .execute(pool)
        .await?;
    Ok(r.rows_affected() > 0)
}

pub async fn refresh_daily(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query("refresh materialized view concurrently mid_rates_1d")
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn holidays(pool: &PgPool, country: &str) -> sqlx::Result<HashSet<NaiveDate>> {
    let rows: Vec<(NaiveDate,)> = sqlx::query_as("select date from holidays where country = $1")
        .bind(country)
        .fetch_all(pool)
        .await?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

pub async fn record_comparison(
    pool: &PgPool,
    id: Uuid,
    corridor: &str,
    mode: &str,
    amount: Decimal,
    filters: &serde_json::Value,
    apply_promos: bool,
) -> sqlx::Result<()> {
    sqlx::query("insert into comparisons (id, corridor_code, mode, amount, filters, apply_promos) values ($1, $2, $3, $4, $5, $6)")
        .bind(id)
        .bind(corridor)
        .bind(mode)
        .bind(amount)
        .bind(Json(filters))
        .bind(apply_promos)
        .execute(pool)
        .await?;
    Ok(())
}

/// Ghi nhận click-out và trả URL website của sản phẩm (FR-CAL-009, BR-20).
pub async fn click_out(
    pool: &PgPool,
    product_id: Uuid,
    comparison_id: Option<Uuid>,
) -> sqlx::Result<Option<String>> {
    let url: Option<(String,)> = sqlx::query_as(
        "select coalesce(nullif(p.website_url, ''), pv.website_url) from products p join providers pv on pv.id = p.provider_id where p.id = $1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    if url.is_some() {
        sqlx::query("insert into click_outs (comparison_id, product_id) values ($1, $2)")
            .bind(comparison_id)
            .bind(product_id)
            .execute(pool)
            .await?;
    }
    Ok(url.map(|u| u.0))
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct ProviderRow {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub legal_name: String,
    pub website_url: String,
    pub vi_support: String,
}

pub async fn providers(pool: &PgPool, corridor: Option<&str>) -> sqlx::Result<Vec<ProviderRow>> {
    sqlx::query_as::<_, ProviderRow>(
        "select pv.id, pv.slug, pv.name, pv.legal_name, pv.website_url, pv.vi_support from providers pv
         where pv.status = 'ACTIVE'
           and ($1::text is null or exists (select 1 from products p where p.provider_id = pv.id and p.corridor_code = $1 and p.status = 'ACTIVE'))
         order by pv.name",
    )
    .bind(corridor)
    .fetch_all(pool)
    .await
}

pub async fn provider(pool: &PgPool, slug: &str) -> sqlx::Result<Option<ProviderRow>> {
    sqlx::query_as::<_, ProviderRow>("select id, slug, name, legal_name, website_url, vi_support from providers where slug = $1 and status = 'ACTIVE'")
        .bind(slug)
        .fetch_optional(pool)
        .await
}

#[derive(Debug, Clone, FromRow, serde::Serialize)]
pub struct LicenseRow {
    pub country: String,
    pub regulator: String,
    pub license_type: String,
    pub license_no: String,
    pub status: String,
    pub verified_at: Option<DateTime<Utc>>,
    pub source_url: String,
}

pub async fn licenses(pool: &PgPool, provider_id: Uuid) -> sqlx::Result<Vec<LicenseRow>> {
    sqlx::query_as::<_, LicenseRow>(
        "select country, regulator, license_type, license_no, status, verified_at, source_url from licenses where provider_id = $1 order by country",
    )
    .bind(provider_id)
    .fetch_all(pool)
    .await
}

#[derive(Debug, Clone, FromRow)]
pub struct ProductInfoRow {
    pub corridor_code: String,
    pub pay_in: String,
    pub payout: String,
    pub fee_mode: String,
    pub limit_min: Decimal,
    pub limit_max: Option<Decimal>,
    pub cash_payin_info: String,
}

pub async fn provider_products(
    pool: &PgPool,
    provider_id: Uuid,
) -> sqlx::Result<Vec<ProductInfoRow>> {
    sqlx::query_as::<_, ProductInfoRow>(
        "select corridor_code, pay_in, payout, fee_mode, limit_min, limit_max, cash_payin_info
         from products where provider_id = $1 and status = 'ACTIVE' order by corridor_code, pay_in, payout",
    )
    .bind(provider_id)
    .fetch_all(pool)
    .await
}
