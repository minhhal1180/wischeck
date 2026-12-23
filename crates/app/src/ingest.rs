//! Dữ liệu thật từ nguồn miễn phí, công khai (không dùng dữ liệu mô phỏng khi `DEMO_MODE=false`).
//!
//! - **Wise**: API so sánh v4 có tài liệu chính thức (`GET https://api.wise.com/v4/comparisons/`),
//!   không cần khóa. Hỏi ở nhiều mức số tiền để dựng lại biểu phí thật và lấy tỷ giá.
//! - **Vietcombank**: bảng tỷ giá XML công khai trên cổng thông tin của ngân hàng. Dùng tỷ giá
//!   *mua chuyển khoản* JPY làm mốc tham khảo "nếu đổi qua ngân hàng" (không phải một kênh chuyển).
//!
//! Tỷ giá thị trường (mid) vẫn lấy ở `jobs::poll_fx` (open.er-api.com, dự phòng currency-api).

use crate::state::AppState;
use chrono::{DateTime, NaiveDateTime, TimeZone, Utc};
use domain::FeeTier;
use rust_decimal::Decimal;
use sqlx::types::Json;
use std::str::FromStr;
use uuid::Uuid;

pub const CORRIDOR: &str = "JP-VN-JPY-VND";
pub const WISE_SLUG: &str = "wise";
const WISE_API: &str = "https://api.wise.com/v4/comparisons/";
/// Các mức số tiền (JPY) dùng để dựng biểu phí. Mức nào Wise không nhận thì bỏ qua.
const WISE_SAMPLES_JPY: [i64; 6] = [10_000, 30_000, 100_000, 300_000, 1_000_000, 3_000_000];
const WISE_SAMPLES_CNY: [i64; 6] = [500, 2_000, 5_000, 20_000, 100_000, 300_000];
pub const VCB_URL: &str = "https://portal.vietcombank.com.vn/Usercontrols/TVPortal.TyGia/pXML.aspx";
pub const VCB_BANK: &str = "VIETCOMBANK";

// ---------------------------------------------------------------------------
// Phần thuần (có test)
// ---------------------------------------------------------------------------

/// Một báo giá Wise cho một số tiền gửi.
#[derive(Debug, Clone, PartialEq)]
pub struct WiseQuote {
    pub amount: Decimal,
    pub fee: Decimal,
    pub rate: Decimal,
    pub received: Decimal,
    /// Thời gian chuyển tối đa Wise công bố, tính bằng phút.
    pub max_minutes: Option<i64>,
    /// Chênh lệch so với tỷ giá thị trường Wise công bố, đơn vị % (0 = đúng tỷ giá thị trường).
    pub markup_pct: Option<Decimal>,
}

fn dec(v: &serde_json::Value) -> Option<Decimal> {
    let s = v.to_string();
    let s = s.trim_matches('"');
    Decimal::from_str(s)
        .or_else(|_| Decimal::from_scientific(s))
        .ok()
}

/// Đọc báo giá của chính Wise từ phản hồi `/v4/comparisons`.
pub fn parse_wise(body: &serde_json::Value, amount: Decimal) -> Option<WiseQuote> {
    let provider = body["providers"]
        .as_array()?
        .iter()
        .find(|p| p["alias"].as_str() == Some("wise"))?;
    let q = provider["quotes"].as_array()?.first()?;
    Some(WiseQuote {
        amount,
        fee: dec(&q["fee"])?,
        rate: dec(&q["rate"])?,
        received: dec(&q["receivedAmount"])?,
        max_minutes: q["deliveryEstimation"]["duration"]["max"]
            .as_str()
            .and_then(iso_duration_minutes),
        markup_pct: dec(&q["markup"]),
    })
}

/// `PT1S` → 1, `PT2H30M` → 150, `P1DT2H` → 1560 (làm tròn lên theo phút).
pub fn iso_duration_minutes(s: &str) -> Option<i64> {
    let s = s.strip_prefix('P')?;
    let (date, time) = s.split_once('T').unwrap_or((s, ""));
    let mut secs: i64 = 0;
    let mut take = |part: &str, units: &[(char, i64)]| -> Option<()> {
        let mut num = String::new();
        for c in part.chars() {
            if c.is_ascii_digit() || c == '.' {
                num.push(c);
            } else {
                let mult = units.iter().find(|(u, _)| *u == c)?.1;
                let n: i64 = num.split('.').next()?.parse().ok()?;
                secs += n * mult;
                num.clear();
            }
        }
        num.is_empty().then_some(())
    };
    take(date, &[('W', 604_800), ('D', 86_400)])?;
    take(time, &[('H', 3600), ('M', 60), ('S', 1)])?;
    Some((secs + 59) / 60)
}

/// Dựng biểu phí từng đoạn tuyến tính đi qua đúng các điểm mẫu `(số tiền, phí)`.
/// Đoạn đầu kéo dài về 0, đoạn cuối không giới hạn trên.
pub fn tiers_from_samples(samples: &[(Decimal, Decimal)]) -> Vec<FeeTier> {
    let mut pts: Vec<(Decimal, Decimal)> = samples.to_vec();
    pts.sort_by_key(|a| a.0);
    pts.dedup_by(|a, b| a.0 == b.0);
    match pts.len() {
        0 => vec![],
        1 => vec![FeeTier::flat(pts[0].1)],
        n => (0..n - 1)
            .map(|i| {
                let (a0, f0) = pts[i];
                let (a1, f1) = pts[i + 1];
                let pct = ((f1 - f0) / (a1 - a0)).round_dp(16);
                FeeTier {
                    min_amount: if i == 0 { Decimal::ZERO } else { a0 },
                    max_amount: (i + 1 < n - 1).then_some(a1),
                    // Không làm tròn `fixed`: phí tại điểm đầu mỗi bậc khớp tuyệt đối với báo giá (tránh hụt 1 ¥ khi làm tròn tiền gửi sau phí).
                    fixed: f0 - pct * a0,
                    pct,
                    min_fee: None,
                    max_fee: None,
                }
            })
            .collect(),
    }
}

/// Tỷ giá một ngoại tệ trong bảng XML của Vietcombank.
#[derive(Debug, Clone, PartialEq)]
pub struct BankRate {
    pub buy_cash: Option<Decimal>,
    pub buy_transfer: Decimal,
    pub sell: Option<Decimal>,
    pub captured_at: Option<DateTime<Utc>>,
}

fn xml_attr(tag: &str, name: &str) -> Option<String> {
    let key = format!("{name}=\"");
    let start = tag.find(&key)? + key.len();
    let end = tag[start..].find('"')? + start;
    Some(tag[start..end].trim().to_string())
}

fn vi_bank_number(s: &str) -> Option<Decimal> {
    let s = s.replace(',', "");
    if s.is_empty() || s == "-" {
        return None;
    }
    Decimal::from_str(&s).ok().filter(|d| *d > Decimal::ZERO)
}

/// Đọc dòng `<Exrate CurrencyCode="JPY" Buy=".." Transfer=".." Sell=".." />` và `<DateTime>` (giờ VN).
pub fn parse_vcb(xml: &str, currency: &str) -> Option<BankRate> {
    let key = format!("CurrencyCode=\"{currency}\"");
    let pos = xml.find(&key)?;
    let tag_start = xml[..pos].rfind('<')?;
    let tag_end = xml[pos..].find('>')? + pos;
    let tag = &xml[tag_start..tag_end];
    let captured_at = xml
        .split_once("<DateTime>")
        .and_then(|(_, rest)| rest.split_once("</DateTime>"))
        .and_then(|(d, _)| NaiveDateTime::parse_from_str(d.trim(), "%m/%d/%Y %I:%M:%S %p").ok())
        .and_then(|n| eta::VN_TZ.from_local_datetime(&n).single())
        .map(|t| t.with_timezone(&Utc));
    Some(BankRate {
        buy_cash: xml_attr(tag, "Buy").as_deref().and_then(vi_bank_number),
        buy_transfer: vi_bank_number(&xml_attr(tag, "Transfer")?)?,
        sell: xml_attr(tag, "Sell").as_deref().and_then(vi_bank_number),
        captured_at,
    })
}

// ---------------------------------------------------------------------------
// Ghi CSDL
// ---------------------------------------------------------------------------

/// Các hành lang về Việt Nam: (mã, nước gửi, tiền gửi, múi giờ, số tiền mặc định, thứ tự).
/// Số tiền mặc định tương đương khoảng 16–20 triệu đồng.
pub const CORRIDORS: [(&str, &str, &str, &str, i64, i32); 3] = [
    (CORRIDOR, "JP", "JPY", "Asia/Tokyo", 100_000, 1),
    ("KR-VN-KRW-VND", "KR", "KRW", "Asia/Seoul", 1_000_000, 2),
    ("CN-VN-CNY-VND", "CN", "CNY", "Asia/Shanghai", 5_000, 3),
];

/// Tạo các hành lang còn thiếu (dùng chung với `seed`).
pub async fn ensure_corridor(pool: &sqlx::PgPool) -> sqlx::Result<()> {
    for (code, country, cur, tz, amount, order) in CORRIDORS {
        sqlx::query(
            "insert into corridors (code, source_country, source_currency, target_currency, source_tz, default_amount, sort_order)
             values ($1, $2, $3, 'VND', $4, $5, $6)
             on conflict (code) do update set sort_order = excluded.sort_order",
        )
        .bind(code)
        .bind(country)
        .bind(cur)
        .bind(tz)
        .bind(Decimal::from(amount))
        .bind(order)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Ẩn/hiện nhà cung cấp mẫu (slug `demo-*`) theo `DEMO_MODE`, và thay mục minh họa trong danh
/// sách tra cứu giấy phép bằng dữ liệu thật khi tắt demo.
pub async fn apply_data_mode(st: &AppState) -> anyhow::Result<()> {
    let status = if st.config.demo_mode {
        "ACTIVE"
    } else {
        "INACTIVE"
    };
    let r =
        sqlx::query("update providers set status = $1 where slug like 'demo-%' and status <> $1")
            .bind(status)
            .execute(&st.pool)
            .await?;
    if !st.config.demo_mode {
        sqlx::query("delete from licensed_entities where license_no like '%minh họa%'")
            .execute(&st.pool)
            .await?;
        // Mục tra cứu giấy phép của các nhà cung cấp thật được thêm khi kéo dữ liệu (upsert_product).
    }
    if r.rows_affected() > 0 {
        st.compare_cache.bump();
        tracing::info!(status, "đã đổi trạng thái nhà cung cấp mẫu");
    }
    Ok(())
}

fn wise_schedule(max_minutes: i64) -> serde_json::Value {
    let p90 = max_minutes.max(1);
    let s = eta::ProductSchedule {
        source_tz: chrono_tz::Asia::Tokyo,
        cutoff_local: None,
        processing_start_local: chrono::NaiveTime::MIN,
        operates_weekend_source: true,
        operates_weekend_payout: true,
        payout_open_vn: chrono::NaiveTime::MIN,
        payout_close_vn: chrono::NaiveTime::from_hms_opt(23, 59, 0).expect("time"),
        processing_minutes_p50: (p90 / 2).max(1),
        processing_minutes_p90: p90,
    };
    serde_json::to_value(s).expect("schedule json")
}

/// Thông tin cố định của một nhà cung cấp thật và sản phẩm JP→VN của họ.
pub struct ProviderSpec {
    /// Hành lang của sản phẩm, ví dụ `JP-VN-JPY-VND`.
    pub corridor: &'static str,
    /// Nước cấp phép (trùng nước gửi của hành lang).
    pub country: &'static str,
    pub slug: &'static str,
    pub name: &'static str,
    pub legal_name: &'static str,
    pub website: &'static str,
    pub regulator: &'static str,
    pub license_no: &'static str,
    pub license_source: &'static str,
    pub pay_in: &'static str,
    pub payout: &'static str,
    pub fee_mode: &'static str,
    pub product_url: &'static str,
    /// Ảnh trong `static/img/providers/` (biểu tượng chính thức của hãng).
    pub logo: &'static str,
    /// Điều kiện sử dụng hiển thị trên thẻ kết quả (rỗng nếu không có).
    pub notice: &'static str,
    /// Hướng dẫn nộp tiền mặt (rỗng thì giữ nội dung đang có, kể cả do quản trị viên nhập).
    pub cash_info: &'static str,
}

/// Tạo (hoặc bật lại) nhà cung cấp, giấy phép, mục tra cứu giấy phép và sản phẩm; cập nhật lịch
/// xử lý và hạn mức. Trả về id sản phẩm.
pub async fn upsert_product(
    pool: &sqlx::PgPool,
    spec: &ProviderSpec,
    schedule: &serde_json::Value,
    limit_min: Decimal,
    limit_max: Option<Decimal>,
) -> anyhow::Result<Uuid> {
    ensure_corridor(pool).await?;
    let (provider_id,): (Uuid,) = sqlx::query_as(
        "insert into providers (slug, name, legal_name, website_url, vi_support, logo_url)
         values ($1, $2, $3, $4, '', $5)
         on conflict (slug) do update set status = 'ACTIVE', logo_url = excluded.logo_url
         returning id",
    )
    .bind(spec.slug)
    .bind(spec.name)
    .bind(spec.legal_name)
    .bind(spec.website)
    .bind(spec.logo)
    .fetch_one(pool)
    .await?;
    sqlx::query(
        "insert into licenses (provider_id, country, regulator, license_type, license_no, status, verified_at, source_url)
         select $1, $5, $2, $6, $3, 'VERIFIED', now(), $4
         where not exists (select 1 from licenses where provider_id = $1 and country = $5)",
    )
    .bind(provider_id)
    .bind(spec.regulator)
    .bind(spec.license_no)
    .bind(spec.license_source)
    .bind(spec.country)
    .bind(match spec.country {
        "KR" => "Small-amount overseas remittance (소액해외송금업)",
        _ => "Funds Transfer Service Provider (資金移動業)",
    })
    .execute(pool)
    .await?;
    sqlx::query(
        "insert into licensed_entities (name, name_normalized, country, regulator, license_no, source_url)
         select $1, $2, $6, $3, $4, $5
         where not exists (select 1 from licensed_entities where license_no = $4)",
    )
    .bind(spec.legal_name)
    .bind(crate::content::normalize_name(&format!("{} {}", spec.name, spec.legal_name)))
    .bind(spec.regulator)
    .bind(spec.license_no)
    .bind(spec.license_source)
    .bind(spec.country)
    .execute(pool)
    .await?;
    let existing: Option<(Uuid,)> = sqlx::query_as(
        "select id from products where provider_id = $1 and corridor_code = $2
         and pay_in = $3 and payout = $4 limit 1",
    )
    .bind(provider_id)
    .bind(spec.corridor)
    .bind(spec.pay_in)
    .bind(spec.payout)
    .fetch_optional(pool)
    .await?;
    let product_id = match existing {
        Some((id,)) => {
            sqlx::query("update products set schedule = $2, limit_min = $3, limit_max = $4, fee_mode = $5, notice = $6,
                         cash_payin_info = case when $7 = '' then cash_payin_info else $7 end, status = 'ACTIVE' where id = $1")
                .bind(id)
                .bind(Json(schedule))
                .bind(limit_min)
                .bind(limit_max)
                .bind(spec.fee_mode)
                .bind(spec.notice)
                .bind(spec.cash_info)
                .execute(pool)
                .await?;
            id
        }
        None => {
            let (id,): (Uuid,) = sqlx::query_as(
                "insert into products (provider_id, corridor_code, pay_in, payout, fee_mode, limit_min, limit_max, schedule, website_url, notice, cash_payin_info)
                 values ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
                 returning id",
            )
            .bind(provider_id)
            .bind(spec.corridor)
            .bind(spec.pay_in)
            .bind(spec.payout)
            .bind(spec.fee_mode)
            .bind(limit_min)
            .bind(limit_max)
            .bind(Json(schedule))
            .bind(spec.product_url)
            .bind(spec.notice)
            .bind(spec.cash_info)
            .fetch_one(pool)
            .await?;
            id
        }
    };
    Ok(product_id)
}

/// Ưu đãi đọc được từ chính trang của hãng khi kéo tỷ giá.
pub struct AutoPromo {
    pub title: &'static str,
    /// Loại ưu đãi như trong bảng `promos` (`FEE_WAIVER`…).
    pub kind: &'static str,
    pub value: Decimal,
    pub new_customer_only: bool,
    pub terms: String,
    pub source_url: &'static str,
}

/// Đồng bộ ưu đãi tự động của một sản phẩm: còn trên trang thì gia hạn 3 ngày, không còn thì ngừng.
/// Ưu đãi nhập tay không bị đụng tới; ưu đãi quản trị viên đã tắt thì không tự bật lại.
/// Trả `true` khi có ưu đãi mới hoặc vừa ngừng.
pub async fn sync_promo(
    pool: &sqlx::PgPool,
    product_id: Uuid,
    promo: Option<&AutoPromo>,
) -> anyhow::Result<bool> {
    let Some(p) = promo else {
        let r = sqlx::query(
            "update promos set status = 'EXPIRED', ends_at = least(ends_at, now())
             where product_id = $1 and origin = 'AUTO' and status <> 'EXPIRED'",
        )
        .bind(product_id)
        .execute(pool)
        .await?;
        return Ok(r.rows_affected() > 0);
    };
    // `ends_at` đã qua = do hệ thống ngừng (bật lại được); còn hạn mà EXPIRED = quản trị viên tắt.
    let (inserted,): (bool,) = sqlx::query_as(
        "insert into promos (product_id, title, kind, value, new_customer_only, ends_at, terms, source_url, origin)
         values ($1, $2, $3, $4, $5, now() + interval '3 days', $6, $7, 'AUTO')
         on conflict (product_id, title) where origin = 'AUTO' do update
         set kind = excluded.kind, value = excluded.value, new_customer_only = excluded.new_customer_only,
             ends_at = excluded.ends_at, terms = excluded.terms, source_url = excluded.source_url,
             status = case when promos.status = 'EXPIRED' and promos.ends_at <= now() then 'ACTIVE'
                           else promos.status end
         returning (xmax = 0)",
    )
    .bind(product_id)
    .bind(p.title)
    .bind(p.kind)
    .bind(p.value)
    .bind(p.new_customer_only)
    .bind(&p.terms)
    .bind(p.source_url)
    .fetch_one(pool)
    .await?;
    Ok(inserted)
}

/// Ghi biểu phí (phiên bản mới chỉ khi phí đổi) và tỷ giá (bỏ qua nếu đã có bản cùng thời điểm).
/// `quarantine = true` thì tỷ giá vào trạng thái chờ duyệt (maker–checker, BR-19).
#[allow(clippy::too_many_arguments)]
pub async fn publish(
    pool: &sqlx::PgPool,
    product_id: Uuid,
    tiers: &[FeeTier],
    rate: Decimal,
    captured_at: DateTime<Utc>,
    source: &str,
    actor: &str,
    quarantine: bool,
) -> anyhow::Result<bool> {
    let current: Option<(Json<Vec<FeeTier>>, i32)> = sqlx::query_as(
        "select tiers, version from fee_schedules where product_id = $1 order by version desc limit 1",
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?;
    if current.as_ref().map(|(t, _)| t.0.as_slice()) != Some(tiers) {
        let version = current.map(|(_, v)| v + 1).unwrap_or(1);
        sqlx::query("insert into fee_schedules (product_id, version, valid_from, tiers, created_by, approved_by) values ($1, $2, now(), $3, $4, $4)")
            .bind(product_id)
            .bind(version)
            .bind(Json(tiers))
            .bind(actor)
            .execute(pool)
            .await?;
        tracing::info!(actor, version, "biểu phí mới");
    }
    let r = sqlx::query(
        "insert into provider_rates (product_id, captured_at, rate, source, status)
         select $1, $2, $3, $4, $5
         where not exists (select 1 from provider_rates where product_id = $1 and captured_at = $2)",
    )
    .bind(product_id)
    .bind(captured_at)
    .bind(rate)
    .bind(source)
    .bind(if quarantine { "QUARANTINED" } else { "PUBLISHED" })
    .execute(pool)
    .await?;
    Ok(r.rows_affected() > 0)
}

const WISE: ProviderSpec = ProviderSpec {
    corridor: CORRIDOR,
    country: "JP",
    slug: WISE_SLUG,
    name: "Wise",
    legal_name: "Wise Payments Japan K.K. (ワイズ・ペイメンツ・ジャパン株式会社)",
    website: "https://wise.com/jp/",
    regulator: "Kanto Local Finance Bureau (関東財務局)",
    license_no: "関東財務局長 第00040号",
    license_source: "https://wise.com/jp/about/corporate",
    pay_in: "BANK_TRANSFER",
    payout: "VN_BANK_ACCOUNT",
    fee_mode: "DEDUCTED",
    product_url: "https://wise.com/jp/",
    logo: "/static/img/providers/wise.png",
    notice: "",
    cash_info: "",
};

/// Wise từ Trung Quốc: thanh toán qua Lakala (拉卡拉), đối tác thanh toán được PBOC cấp phép
/// (help article 2955298). Chỉ người không phải công dân Trung Quốc đại lục, đã/đang làm việc ở
/// Trung Quốc, có hồ sơ thuế trong 3 năm; chỉ chuyển tới tài khoản đứng tên mình.
const WISE_CN: ProviderSpec = ProviderSpec {
    corridor: "CN-VN-CNY-VND",
    country: "CN",
    slug: WISE_SLUG,
    name: "Wise",
    legal_name: "Wise Payments Japan K.K. (ワイズ・ペイメンツ・ジャパン株式会社)",
    website: "https://wise.com/",
    regulator: "People's Bank of China — qua đối tác thanh toán Lakala (拉卡拉支付)",
    license_no: "Đối tác thanh toán được PBOC cấp phép (theo Wise công bố)",
    license_source: "https://wise.com/help/articles/2955298/guide-to-cny-transfers",
    pay_in: "BANK_TRANSFER",
    payout: "VN_BANK_ACCOUNT",
    fee_mode: "DEDUCTED",
    product_url: "https://wise.com/help/articles/2955298/guide-to-cny-transfers",
    logo: "/static/img/providers/wise.png",
    notice: "Chỉ dành cho người không phải công dân Trung Quốc đại lục, đang/đã làm việc ở Trung Quốc, có hồ sơ nộp thuế 3 năm gần nhất; chỉ chuyển vào tài khoản đứng tên chính mình (không chuyển thẳng cho người nhà).",
    cash_info: "",
};

/// Một tuyến Wise cần kéo: đồng tiền gửi, các mức số tiền mẫu, mức tham chiếu, hạn mức.
struct WiseRoute {
    spec: &'static ProviderSpec,
    currency: &'static str,
    samples: &'static [i64],
    reference: i64,
    limit_max: Option<i64>,
}

const WISE_ROUTES: [WiseRoute; 2] = [
    WiseRoute {
        spec: &WISE,
        currency: "JPY",
        samples: &WISE_SAMPLES_JPY,
        reference: 100_000,
        limit_max: None,
    },
    WiseRoute {
        spec: &WISE_CN,
        currency: "CNY",
        samples: &WISE_SAMPLES_CNY,
        reference: 5_000,
        // "Bank transfer from your Chinese bank app: Up to 300,000 CNY per transfer".
        limit_max: Some(300_000),
    },
];

/// Kéo báo giá Wise cho mọi tuyến; lỗi một tuyến không chặn tuyến khác. Trả tổng số báo giá.
pub async fn ingest_wise(st: &AppState) -> anyhow::Result<usize> {
    let mut total = 0;
    let mut errors = Vec::new();
    for route in &WISE_ROUTES {
        match ingest_wise_route(st, route).await {
            Ok(n) => total += n,
            Err(e) => errors.push(format!("{}: {e}", route.currency)),
        }
    }
    anyhow::ensure!(errors.is_empty() || total > 0, "{}", errors.join("; "));
    for e in &errors {
        tracing::warn!(error = %e, "wise: một tuyến lỗi");
    }
    Ok(total)
}

/// Kéo báo giá Wise của một tuyến, cập nhật biểu phí (phiên bản mới chỉ khi phí đổi) và ghi tỷ giá.
async fn ingest_wise_route(st: &AppState, route: &WiseRoute) -> anyhow::Result<usize> {
    let mut quotes = Vec::new();
    for &amt in route.samples {
        let res = st
            .http
            .get(WISE_API)
            .query(&[
                ("sourceCurrency", route.currency),
                ("targetCurrency", "VND"),
                ("sendAmount", &amt.to_string()),
            ])
            .send()
            .await;
        let body: serde_json::Value = match res {
            Ok(r) if r.status().is_success() => match r.json().await {
                Ok(b) => b,
                Err(e) => {
                    tracing::warn!(amt, error = %e, "wise: không đọc được phản hồi");
                    continue;
                }
            },
            Ok(r) => {
                tracing::debug!(amt, status = %r.status(), "wise: bỏ qua mức số tiền");
                continue;
            }
            Err(e) => {
                tracing::warn!(amt, error = %e, "wise: lỗi mạng");
                continue;
            }
        };
        if let Some(q) = parse_wise(&body, Decimal::from(amt)) {
            // Kiểm tra chéo: phí trừ vào số tiền gửi, nhận ≈ (A − phí) × tỷ giá (sai số < 0,1%).
            let expect = (q.amount - q.fee) * q.rate;
            let ok = expect > Decimal::ZERO
                && ((q.received - expect).abs() / expect) < Decimal::new(1, 3);
            if ok {
                quotes.push(q);
            } else {
                tracing::warn!(
                    amt,
                    ?q,
                    "wise: báo giá không khớp công thức phí trừ vào tiền gửi, bỏ qua"
                );
            }
        }
    }
    anyhow::ensure!(
        quotes.len() >= 2,
        "wise: không đủ báo giá hợp lệ ({})",
        quotes.len()
    );

    let reference = quotes
        .iter()
        .find(|q| q.amount == Decimal::from(route.reference))
        .unwrap_or(&quotes[0]);
    let rate = reference.rate;
    // Tỷ giá thị trường theo thời gian thực: Wise công bố markup so với tỷ giá thị trường
    // (thường 0), nên mid = rate / (1 − markup%). Nguồn open.er-api chỉ cập nhật mỗi ngày.
    let mid = reference.markup_pct.and_then(|m| {
        let k = Decimal::ONE - m / Decimal::ONE_HUNDRED;
        (k > Decimal::ZERO && m >= Decimal::ZERO && m < Decimal::from(5))
            .then(|| (rate / k).round_dp(6))
    });
    let max_minutes = quotes
        .iter()
        .filter_map(|q| q.max_minutes)
        .max()
        .unwrap_or(15);
    let samples: Vec<_> = quotes.iter().map(|q| (q.amount, q.fee)).collect();
    let tiers = tiers_from_samples(&samples);

    let pool = &st.pool;
    let product_id = upsert_product(
        pool,
        route.spec,
        &wise_schedule(max_minutes),
        Decimal::ONE,
        route.limit_max.map(Decimal::from),
    )
    .await?;
    let now = Utc::now();
    publish(
        pool,
        product_id,
        &tiers,
        rate,
        now,
        "PUBLIC_API",
        "wise-api",
        false,
    )
    .await?;
    if let Some(mid) = mid {
        let pair = format!("{}-VND", route.currency);
        crate::db::insert_mid(pool, &pair, now, mid, "wise.com (tỷ giá thị trường)").await?;
        crate::db::refresh_daily(pool).await?;
    }
    st.compare_cache.bump();
    Ok(quotes.len())
}

/// Kéo tỷ giá của Vietcombank cho mọi đồng tiền gửi đang có hành lang (mốc "đổi qua ngân hàng").
pub async fn ingest_vcb(st: &AppState) -> anyhow::Result<bool> {
    let xml = st
        .http
        .get(VCB_URL)
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let mut inserted = false;
    for c in crate::db::corridors(&st.pool).await? {
        let Some(r) = parse_vcb(&xml, &c.source_currency) else {
            tracing::warn!(currency = %c.source_currency, "vietcombank: không thấy dòng tỷ giá");
            continue;
        };
        let res = sqlx::query(
            "insert into bank_rates (bank, currency, captured_at, buy_cash, buy_transfer, sell, source_url)
             values ($1, $2, $3, $4, $5, $6, $7) on conflict do nothing",
        )
        .bind(VCB_BANK)
        .bind(&c.source_currency)
        .bind(r.captured_at.unwrap_or_else(Utc::now))
        .bind(r.buy_cash)
        .bind(r.buy_transfer)
        .bind(r.sell)
        .bind(VCB_URL)
        .execute(&st.pool)
        .await?;
        inserted |= res.rows_affected() > 0;
    }
    if inserted {
        st.compare_cache.bump();
    }
    Ok(inserted)
}

/// Chạy tất cả nguồn thật một lượt; lỗi của nguồn này không chặn nguồn khác.
pub async fn run_all(st: &AppState) {
    if st.config.demo_mode {
        return; // chế độ demo dùng dữ liệu mẫu
    }
    match ingest_wise(st).await {
        Ok(n) => tracing::info!(quotes = n, "ingest.wise xong"),
        Err(e) => tracing::warn!(error = %e, "ingest.wise lỗi"),
    }
    match ingest_vcb(st).await {
        Ok(new) => tracing::info!(new, "ingest.vietcombank xong"),
        Err(e) => tracing::warn!(error = %e, "ingest.vietcombank lỗi"),
    }
    // Trang công khai của các hãng đã kiểm tra điều khoản (DCOM, Brastel).
    crate::scrape::run_all(st).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn parse_wise_quote() {
        let body: serde_json::Value = serde_json::from_str(
            r#"{"providers":[{"alias":"other","quotes":[{"fee":1,"rate":1,"receivedAmount":1}]},
                {"alias":"wise","name":"Wise","quotes":[{"fee":1244.0,"rate":161.466,"receivedAmount":15945736.0,
                 "deliveryEstimation":{"duration":{"min":"PT1S","max":"PT2H"}}}]}]}"#,
        )
        .unwrap();
        let q = parse_wise(&body, dec!(100000)).unwrap();
        assert_eq!(q.fee, dec!(1244.0));
        assert_eq!(q.rate, dec!(161.466));
        assert_eq!(q.received, dec!(15945736.0));
        assert_eq!(q.max_minutes, Some(120));
        assert_eq!(q.markup_pct, None);
        assert!(parse_wise(&serde_json::json!({"providers": []}), dec!(1)).is_none());
    }

    #[test]
    fn iso_durations() {
        assert_eq!(iso_duration_minutes("PT1S"), Some(1));
        assert_eq!(iso_duration_minutes("PT2H30M"), Some(150));
        assert_eq!(iso_duration_minutes("P1DT2H"), Some(1560));
        assert_eq!(iso_duration_minutes("P2D"), Some(2880));
        assert_eq!(iso_duration_minutes("abc"), None);
        assert_eq!(iso_duration_minutes("PT5X"), None);
    }

    #[test]
    fn tiers_pass_through_samples() {
        // Số liệu Wise thật ngày 22/12/2026: 30.000 → 584 ¥, 100.000 → 1.244 ¥, 300.000 → 3.126 ¥.
        let s = [
            (dec!(100000), dec!(1244)),
            (dec!(30000), dec!(584)),
            (dec!(300000), dec!(3126)),
        ];
        let tiers = tiers_from_samples(&s);
        assert_eq!(tiers.len(), 2);
        assert_eq!(tiers[0].min_amount, Decimal::ZERO);
        assert_eq!(tiers[0].max_amount, Some(dec!(100000)));
        assert_eq!(tiers[1].max_amount, None);
        let fee_at = |x: Decimal| {
            tiers
                .iter()
                .find(|t| t.contains(x))
                .map(|t| t.fee(x).round_dp(2))
                .unwrap()
        };
        assert_eq!(fee_at(dec!(30000)), dec!(584));
        assert_eq!(fee_at(dec!(100000)), dec!(1244));
        assert_eq!(fee_at(dec!(300000)), dec!(3126));
        // Giữa hai điểm: nội suy tuyến tính.
        assert_eq!(fee_at(dec!(65000)), dec!(914));
        // Tại điểm đầu mỗi bậc, phí khớp tuyệt đối (không có phần lẻ).
        assert_eq!(tiers[1].fee(dec!(100000)).normalize(), dec!(1244));
        assert_eq!(
            tiers_from_samples(&[(dec!(5), dec!(7))]),
            vec![FeeTier::flat(dec!(7))]
        );
        assert!(tiers_from_samples(&[]).is_empty());
    }

    #[test]
    fn parse_vietcombank_xml() {
        let xml = r#"<ExrateList><DateTime>12/22/2026 8:49:34 PM</DateTime>
            <Exrate CurrencyCode="USD" CurrencyName="US DOLLAR" Buy="25,950.00" Transfer="25,980.00" Sell="26,340.00" />
            <Exrate CurrencyCode="JPY" CurrencyName="YEN                 " Buy="155.46" Transfer="157.03" Sell="166.17" />
            <Exrate CurrencyCode="KWD" CurrencyName="KUWAITI DINAR" Buy="-" Transfer="84,000.00" Sell="87,000.00" />
            </ExrateList>"#;
        let jpy = parse_vcb(xml, "JPY").unwrap();
        assert_eq!(jpy.buy_cash, Some(dec!(155.46)));
        assert_eq!(jpy.buy_transfer, dec!(157.03));
        assert_eq!(jpy.sell, Some(dec!(166.17)));
        assert_eq!(
            jpy.captured_at.unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 22, 13, 49, 34).unwrap()
        );
        assert_eq!(parse_vcb(xml, "USD").unwrap().buy_transfer, dec!(25980.00));
        assert_eq!(parse_vcb(xml, "KWD").unwrap().buy_cash, None);
        assert!(parse_vcb(xml, "EUR").is_none());
    }
}
