//! DTO của JSON API — khớp `docs/openapi.yaml`. Tiền và tỷ giá tuần tự hóa dạng chuỗi.

use chrono::{DateTime, Utc};
use domain::{FeeMode, PayInMethod, PayoutMethod, RateSource, SpeedClass};
use quote_engine::{AppliedPromo, Cost, IneligibleReason};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ModeDto {
    #[default]
    Send,
    Receive,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Filters {
    #[serde(default)]
    pub pay_in: Vec<PayInMethod>,
    #[serde(default)]
    pub payout: Vec<PayoutMethod>,
    #[serde(default)]
    pub speed: Vec<SpeedClass>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CompareRequest {
    pub corridor: String,
    #[serde(default)]
    pub mode: ModeDto,
    pub amount: String,
    #[serde(default)]
    pub filters: Filters,
    #[serde(default)]
    pub apply_promos: bool,
}

/// Mốc tham khảo "nếu đổi qua ngân hàng": tỷ giá mua chuyển khoản niêm yết của ngân hàng Việt Nam,
/// chưa tính phí chuyển của ngân hàng gửi ở nước ngoài và ngân hàng trung gian.
#[derive(Debug, Clone, Serialize)]
pub struct BankReferenceDto {
    pub bank: String,
    /// Luôn là `BUY_TRANSFER` (tỷ giá mua chuyển khoản).
    pub rate_kind: String,
    pub rate: Decimal,
    pub captured_at: DateTime<Utc>,
    /// Chế độ SEND: số VND nhận được nếu đổi toàn bộ số tiền gửi theo tỷ giá này.
    pub receive_amount: Option<Decimal>,
    /// Chế độ RECEIVE: số ngoại tệ cần đổi để nhận đủ số VND yêu cầu.
    pub pay_amount: Option<Decimal>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MidRateDto {
    pub pair: String,
    pub rate: Decimal,
    pub source: String,
    pub captured_at: DateTime<Utc>,
    pub stale: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderSummary {
    pub slug: String,
    pub name: String,
    pub licensed: bool,
    /// Đường dẫn ảnh logo (biểu tượng chính thức của hãng), nếu có.
    pub logo_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EtaDto {
    pub speed_class: SpeedClass,
    pub earliest: DateTime<Utc>,
    pub latest: DateTime<Utc>,
    pub delayed_by_holiday: bool,
    pub explanation_code: eta::Explanation,
    pub explanation: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FreshnessStatus {
    Fresh,
    Stale,
}

#[derive(Debug, Clone, Serialize)]
pub struct FreshnessDto {
    pub status: FreshnessStatus,
    pub source: RateSource,
    pub captured_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QuoteDto {
    pub rank: usize,
    pub product_id: String,
    pub provider: ProviderSummary,
    pub pay_in_method: PayInMethod,
    pub payout_method: PayoutMethod,
    pub eligible: bool,
    pub ineligible_reason: Option<IneligibleReason>,
    pub pay_amount: Decimal,
    pub converted_amount: Decimal,
    pub fee: Decimal,
    pub fee_mode: FeeMode,
    pub payout_fee_vnd: Decimal,
    pub rate: Decimal,
    pub receive_amount: Decimal,
    pub delta_vs_best: Decimal,
    pub cost: Option<Cost>,
    pub summary_text: String,
    pub eta: EtaDto,
    pub freshness: FreshnessDto,
    pub promo: Option<AppliedPromo>,
    pub under_review: bool,
    pub cash_payin_info: String,
    /// Điều kiện sử dụng đặc biệt (rỗng nếu không có).
    pub notice: String,
    pub click_out_url: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CompareResponse {
    pub comparison_id: String,
    pub corridor: String,
    pub mode: ModeDto,
    pub amount: Decimal,
    pub source_currency: domain::Currency,
    pub target_currency: domain::Currency,
    pub mid_rate: Option<MidRateDto>,
    pub benchmark_receive: Option<Decimal>,
    pub bank_reference: Option<BankReferenceDto>,
    pub hidden_count: usize,
    pub results: Vec<QuoteDto>,
    pub disclaimer: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryPoint {
    pub t: chrono::NaiveDate,
    pub rate: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoryStats {
    pub min: Decimal,
    pub max: Decimal,
    pub avg: Decimal,
    pub current: Decimal,
    pub current_vs_avg_pct: Decimal,
}

#[derive(Debug, Clone, Serialize)]
pub struct RateHistory {
    pub pair: String,
    pub range: String,
    pub interval: String,
    pub stats: Option<HistoryStats>,
    pub points: Vec<HistoryPoint>,
}
