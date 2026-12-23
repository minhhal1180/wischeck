//! Kiểu dữ liệu nghiệp vụ dùng chung của Wischeck.
//!
//! Crate này **thuần**: không phụ thuộc tokio, sqlx hay reqwest (SRS CON-03).
//! Mọi số tiền và tỷ giá dùng [`Decimal`] (SRS CON-02).

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

pub use rust_decimal;

// ---------------------------------------------------------------------------
// Tiền tệ
// ---------------------------------------------------------------------------

/// Loại tiền được hỗ trợ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Currency {
    JPY,
    KRW,
    CNY,
    TWD,
    USD,
    EUR,
    VND,
}

impl Currency {
    /// Số chữ số thập phân của đơn vị nhỏ nhất (ISO 4217).
    pub const fn minor_units(self) -> u32 {
        match self {
            Currency::JPY | Currency::KRW | Currency::VND => 0,
            Currency::CNY | Currency::TWD | Currency::USD | Currency::EUR => 2,
        }
    }

    /// Giá trị của một đơn vị nhỏ nhất, ví dụ 1 (JPY) hoặc 0.01 (USD).
    pub fn unit(self) -> Decimal {
        Decimal::new(1, self.minor_units())
    }

    pub const fn code(self) -> &'static str {
        match self {
            Currency::JPY => "JPY",
            Currency::KRW => "KRW",
            Currency::CNY => "CNY",
            Currency::TWD => "TWD",
            Currency::USD => "USD",
            Currency::EUR => "EUR",
            Currency::VND => "VND",
        }
    }

    pub const fn symbol(self) -> &'static str {
        match self {
            Currency::JPY => "¥",
            Currency::KRW => "₩",
            // Phân biệt với yên Nhật (¥).
            Currency::CNY => "CN¥",
            Currency::TWD => "NT$",
            Currency::USD => "US$",
            Currency::EUR => "€",
            Currency::VND => "đ",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s.to_ascii_uppercase().as_str() {
            "JPY" => Currency::JPY,
            "KRW" => Currency::KRW,
            "CNY" => Currency::CNY,
            "TWD" => Currency::TWD,
            "USD" => Currency::USD,
            "EUR" => Currency::EUR,
            "VND" => Currency::VND,
            _ => return None,
        })
    }

    /// Làm tròn xuống tới đơn vị nhỏ nhất.
    pub fn floor(self, x: Decimal) -> Decimal {
        x.round_dp_with_strategy(
            self.minor_units(),
            rust_decimal::RoundingStrategy::ToNegativeInfinity,
        )
    }

    /// Làm tròn lên tới đơn vị nhỏ nhất.
    pub fn ceil(self, x: Decimal) -> Decimal {
        x.round_dp_with_strategy(
            self.minor_units(),
            rust_decimal::RoundingStrategy::ToPositiveInfinity,
        )
    }
}

impl std::fmt::Display for Currency {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}

// ---------------------------------------------------------------------------
// Hành lang & phương thức
// ---------------------------------------------------------------------------

/// Hành lang chuyển tiền, ví dụ `JP-VN-JPY-VND`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Corridor {
    pub code: String,
    pub source_country: String,
    pub source_currency: Currency,
    pub target_currency: Currency,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PayInMethod {
    BankTransfer,
    DebitCard,
    CreditCard,
    ConvenienceStore,
    AtmCash,
    LocalEwallet,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PayoutMethod {
    VnBankAccount,
    Momo,
    Zalopay,
    OtherEwallet,
    CashPickup,
    HomeDelivery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum SpeedClass {
    Instant,
    SameDay,
    OneToThreeDays,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum RateSource {
    PartnerFeed,
    PublicApi,
    Scrape,
    Manual,
    Simulated,
}

// ---------------------------------------------------------------------------
// Phí & tỷ giá của sản phẩm
// ---------------------------------------------------------------------------

/// Cách thu phí phía gửi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FeeMode {
    /// Phí trừ vào số tiền gửi: `C = A − F(A)`.
    Deducted,
    /// Phí cộng thêm: người gửi trả `C + F(C)`.
    OnTop,
}

/// Một bậc phí: áp dụng khi số tiền nằm trong `[min_amount, max_amount)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeTier {
    pub min_amount: Decimal,
    pub max_amount: Option<Decimal>,
    pub fixed: Decimal,
    /// Tỷ lệ dạng thập phân: `0.005` = 0,5%.
    pub pct: Decimal,
    pub min_fee: Option<Decimal>,
    pub max_fee: Option<Decimal>,
}

impl FeeTier {
    pub fn flat(fixed: Decimal) -> Self {
        FeeTier {
            min_amount: Decimal::ZERO,
            max_amount: None,
            fixed,
            pct: Decimal::ZERO,
            min_fee: None,
            max_fee: None,
        }
    }

    pub fn contains(&self, x: Decimal) -> bool {
        x >= self.min_amount && self.max_amount.is_none_or(|m| x < m)
    }

    /// `clamp(fixed + pct × x, min_fee, max_fee)`, không âm.
    pub fn fee(&self, x: Decimal) -> Decimal {
        let mut f = self.fixed + self.pct * x;
        if let Some(lo) = self.min_fee {
            f = f.max(lo);
        }
        if let Some(hi) = self.max_fee {
            f = f.min(hi);
        }
        f.max(Decimal::ZERO)
    }
}

/// Biểu phí của một sản phẩm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeeSchedule {
    pub tiers: Vec<FeeTier>,
    /// Phí phía nhận tại Việt Nam (`Fr`), tính bằng VND.
    pub payout_fee_vnd: Decimal,
}

impl FeeSchedule {
    pub fn flat(fixed: Decimal) -> Self {
        FeeSchedule {
            tiers: vec![FeeTier::flat(fixed)],
            payout_fee_vnd: Decimal::ZERO,
        }
    }

    pub fn tier_for(&self, x: Decimal) -> Option<&FeeTier> {
        self.tiers.iter().find(|t| t.contains(x))
    }

    /// Phí phía gửi `F(x)`; `None` nếu không bậc nào bao phủ `x`.
    pub fn fee_for(&self, x: Decimal) -> Option<Decimal> {
        self.tier_for(x).map(|t| t.fee(x))
    }
}

/// Tỷ giá theo số tiền: áp dụng bậc có `min_amount` lớn nhất ≤ số tiền quy đổi.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateTier {
    pub min_amount: Decimal,
    /// Số VND cho 1 đơn vị ngoại tệ.
    pub rate: Decimal,
}

pub fn rate_for(tiers: &[RateTier], converted: Decimal) -> Option<Decimal> {
    tiers
        .iter()
        .filter(|t| t.min_amount <= converted)
        .max_by(|a, b| a.min_amount.cmp(&b.min_amount))
        .map(|t| t.rate)
}

/// Cách làm tròn số VND thực nhận.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum VndRounding {
    #[default]
    Floor1,
    Floor1000,
    Round1000,
}

impl VndRounding {
    pub fn apply(self, x: Decimal) -> Decimal {
        use rust_decimal::RoundingStrategy as R;
        let thousand = Decimal::from(1000);
        match self {
            VndRounding::Floor1 => x.round_dp_with_strategy(0, R::ToNegativeInfinity),
            VndRounding::Floor1000 => {
                (x / thousand).round_dp_with_strategy(0, R::ToNegativeInfinity) * thousand
            }
            VndRounding::Round1000 => {
                (x / thousand).round_dp_with_strategy(0, R::MidpointAwayFromZero) * thousand
            }
        }
    }
}

/// Hạn mức mỗi giao dịch, áp dụng trên số tiền quy đổi `C`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Limits {
    pub min: Decimal,
    pub max: Option<Decimal>,
}

// ---------------------------------------------------------------------------
// Ưu đãi
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum PromoKind {
    /// Giảm phí; `value = 0` nghĩa là miễn toàn bộ phí.
    FeeWaiver,
    /// Cộng thêm `value` VND vào tỷ giá.
    RateBoostAbs,
    /// Nhân tỷ giá với `1 + value`.
    RateBoostPct,
    /// Cộng thẳng `value` VND vào số thực nhận.
    FixedBonusVnd,
    /// Hoàn tiền sau, không cộng vào số thực nhận.
    Cashback,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Promo {
    pub id: String,
    pub title: String,
    pub kind: PromoKind,
    pub value: Decimal,
    pub new_customer_only: bool,
    pub min_amount: Decimal,
    pub max_amount: Option<Decimal>,
}

impl Promo {
    pub fn applies_to_amount(&self, x: Decimal) -> bool {
        x >= self.min_amount && self.max_amount.is_none_or(|m| x <= m)
    }
}

// ---------------------------------------------------------------------------
// Ảnh chụp sản phẩm để tính toán
// ---------------------------------------------------------------------------

/// Mọi dữ liệu Quote Engine cần về một sản phẩm tại một thời điểm (SRS §3.1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProductSnapshot {
    pub product_id: String,
    pub provider_slug: String,
    pub provider_name: String,
    pub source_currency: Currency,
    pub pay_in: PayInMethod,
    pub payout: PayoutMethod,
    pub fee_mode: FeeMode,
    pub fees: FeeSchedule,
    pub rates: Vec<RateTier>,
    pub limits: Limits,
    pub vnd_rounding: VndRounding,
    pub rate_source: RateSource,
    pub rate_captured_at: DateTime<Utc>,
    pub promos: Vec<Promo>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn currency_rounding() {
        assert_eq!(Currency::JPY.floor(dec!(99.9)), dec!(99));
        assert_eq!(Currency::USD.floor(dec!(10.019)), dec!(10.01));
        assert_eq!(Currency::USD.ceil(dec!(10.011)), dec!(10.02));
        assert_eq!(Currency::JPY.unit(), dec!(1));
        assert_eq!(Currency::TWD.unit(), dec!(0.01));
    }

    #[test]
    fn fee_tier_clamp() {
        let t = FeeTier {
            min_amount: dec!(0),
            max_amount: Some(dec!(100000)),
            fixed: dec!(0),
            pct: dec!(0.01),
            min_fee: Some(dec!(300)),
            max_fee: Some(dec!(800)),
        };
        assert_eq!(t.fee(dec!(10000)), dec!(300));
        assert_eq!(t.fee(dec!(50000)), dec!(500));
        assert_eq!(t.fee(dec!(99999)), dec!(800));
        assert!(!t.contains(dec!(100000)));
    }

    #[test]
    fn rate_tiers_pick_highest_applicable() {
        let tiers = vec![
            RateTier {
                min_amount: dec!(0),
                rate: dec!(171.0),
            },
            RateTier {
                min_amount: dec!(200000),
                rate: dec!(171.5),
            },
        ];
        assert_eq!(rate_for(&tiers, dec!(100000)), Some(dec!(171.0)));
        assert_eq!(rate_for(&tiers, dec!(200000)), Some(dec!(171.5)));
    }

    #[test]
    fn vnd_rounding() {
        assert_eq!(VndRounding::Floor1.apply(dec!(16962126.6)), dec!(16962126));
        assert_eq!(VndRounding::Floor1000.apply(dec!(16962126)), dec!(16962000));
        assert_eq!(VndRounding::Round1000.apply(dec!(16962500)), dec!(16963000));
    }
}
