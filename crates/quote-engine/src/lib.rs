//! Quote Engine của Wischeck (SRS §3).
//!
//! Hàm thuần: nhận dữ liệu sản phẩm + tỷ giá thị trường, trả kết quả tính toán.
//! Không IO, không thời gian thực, không số thực dấu phẩy động.

use domain::{rate_for, FeeMode, FeeTier, ProductSnapshot, Promo, PromoKind};
use rust_decimal::Decimal;
use serde::Serialize;

mod split;
pub use split::{split_brute_force, split_transfer, SplitPart, SplitPlan, SplitResult};

/// Chế độ nhập số tiền.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Mode {
    /// Người dùng nhập tổng ngoại tệ bỏ ra `A`.
    Send,
    /// Người dùng nhập số VND muốn người nhận nhận được `T`.
    Receive,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompareInput {
    pub mode: Mode,
    pub amount: Decimal,
    pub apply_promos: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum IneligibleReason {
    BelowMin,
    AboveMax,
    NoFeeTier,
    NoRate,
    NotFeasible,
}

/// Bóc tách chi phí so với tỷ giá thị trường (SRS §3.2).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Cost {
    /// Phí niêm yết quy ra VND theo tỷ giá thị trường: `(A − C) × M + Fr`.
    pub fee_cost_vnd: Decimal,
    /// Phí ẩn qua tỷ giá: `C × (M − R)`. Âm nghĩa là tỷ giá tốt hơn thị trường.
    pub fx_markup_vnd: Decimal,
    /// Tổng chi phí thực: `A × M − V`.
    pub total_cost_vnd: Decimal,
    /// `(M − R) / M × 100`, 4 chữ số thập phân.
    pub markup_pct: Decimal,
    /// `TC / (A × M) × 100`, 4 chữ số thập phân.
    pub total_cost_pct: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppliedPromo {
    pub promo_id: String,
    pub title: String,
    pub kind: PromoKind,
    pub first_transfer_only: bool,
}

/// Kết quả tính cho một sản phẩm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Quote {
    pub product_id: String,
    pub rank: usize,
    pub eligible: bool,
    pub ineligible_reason: Option<IneligibleReason>,
    /// Tổng ngoại tệ người gửi trả `P`.
    pub pay_amount: Decimal,
    /// Ngoại tệ được quy đổi `C`.
    pub converted_amount: Decimal,
    /// Phí phía gửi `F` (sau ưu đãi).
    pub fee: Decimal,
    pub payout_fee_vnd: Decimal,
    /// Tỷ giá áp dụng `R` (sau ưu đãi).
    pub rate: Decimal,
    /// VND thực nhận `V`.
    pub receive_amount: Decimal,
    /// SEND: chênh lệch VND so với kênh tốt nhất (≤ 0).
    /// RECEIVE: chênh lệch ngoại tệ phải trả so với kênh tốt nhất (≤ 0 nghĩa là trả nhiều hơn).
    pub delta_vs_best: Decimal,
    pub cost: Option<Cost>,
    pub promo: Option<AppliedPromo>,
}

/// Lõi tính toán khi đã biết sản phẩm và số tiền bỏ ra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Core {
    pub pay: Decimal,
    pub converted: Decimal,
    pub fee: Decimal,
    pub rate: Decimal,
    pub receive: Decimal,
}

const PCT_DP: u32 = 4;

fn hundred() -> Decimal {
    Decimal::ONE_HUNDRED
}

/// Phí sau khi áp ưu đãi giảm phí.
fn waive(fee: Decimal, promo: Option<&Promo>) -> Decimal {
    match promo {
        Some(p) if p.kind == PromoKind::FeeWaiver => {
            if p.value.is_zero() {
                Decimal::ZERO
            } else {
                (fee - p.value).max(Decimal::ZERO)
            }
        }
        _ => fee,
    }
}

fn boosted_rate(rate: Decimal, promo: Option<&Promo>) -> Decimal {
    match promo {
        Some(p) if p.kind == PromoKind::RateBoostAbs => rate + p.value,
        Some(p) if p.kind == PromoKind::RateBoostPct => rate * (Decimal::ONE + p.value),
        _ => rate,
    }
}

/// Giá trị lớn nhất (bội số của `unit`) trong `[lo, hi]` thỏa `ok`, giả định `ok` đơn điệu giảm.
fn max_satisfying(
    lo: Decimal,
    hi: Decimal,
    unit: Decimal,
    ok: impl Fn(Decimal) -> bool,
) -> Option<Decimal> {
    if lo > hi || !ok(lo) {
        return None;
    }
    let (mut good, mut bad_hi) = (lo, hi);
    while good < bad_hi {
        let steps = ((bad_hi - good) / unit).ceil();
        let mid = good + (steps / Decimal::TWO).ceil() * unit;
        if ok(mid) {
            good = mid;
        } else {
            bad_hi = mid - unit;
        }
    }
    Some(good)
}

/// Giá trị nhỏ nhất (bội số của `unit`) trong `[lo, hi]` thỏa `ok`, giả định `ok` đơn điệu tăng.
fn min_satisfying(
    lo: Decimal,
    hi: Decimal,
    unit: Decimal,
    ok: impl Fn(Decimal) -> bool,
) -> Option<Decimal> {
    if lo > hi || !ok(hi) {
        return None;
    }
    let (mut bad_lo, mut good) = (lo, hi);
    if ok(lo) {
        return Some(lo);
    }
    while good - bad_lo > unit {
        let steps = ((good - bad_lo) / unit).floor();
        let mid = bad_lo + (steps / Decimal::TWO).floor() * unit;
        if ok(mid) {
            good = mid;
        } else {
            bad_lo = mid;
        }
    }
    Some(good)
}

/// Biên trên (bao gồm) của một bậc phí, làm tròn theo đơn vị tiền tệ.
fn tier_hi_incl(t: &FeeTier, cap: Decimal, cur: domain::Currency) -> Decimal {
    match t.max_amount {
        Some(m) => {
            let mut h = cur.floor(m);
            if h >= m {
                h -= cur.unit();
            }
            h.min(cap)
        }
        None => cap,
    }
}

/// Phí cộng thêm: tìm `C` lớn nhất sao cho `C + F(C) ≤ A` (SRS §3.2).
fn solve_on_top(p: &ProductSnapshot, a: Decimal, promo: Option<&Promo>) -> Option<Decimal> {
    let cur = p.source_currency;
    let unit = cur.unit();
    p.fees
        .tiers
        .iter()
        .filter_map(|t| {
            let lo = cur.ceil(t.min_amount).max(unit);
            let hi = tier_hi_incl(t, cur.floor(a), cur);
            max_satisfying(lo, hi, unit, |c| c + waive(t.fee(c), promo) <= a)
        })
        .max()
}

/// SEND: tính lõi khi người gửi bỏ ra tổng `a` (đơn vị ngoại tệ).
pub fn send_core(
    p: &ProductSnapshot,
    a: Decimal,
    promo: Option<&Promo>,
) -> Result<Core, IneligibleReason> {
    let cur = p.source_currency;
    let (pay, converted, fee) = match p.fee_mode {
        FeeMode::Deducted => {
            let f = waive(p.fees.fee_for(a).ok_or(IneligibleReason::NoFeeTier)?, promo);
            let c = cur.floor(a - f);
            (a, c, f)
        }
        FeeMode::OnTop => {
            let c = solve_on_top(p, a, promo).ok_or(IneligibleReason::NotFeasible)?;
            let f = waive(p.fees.fee_for(c).ok_or(IneligibleReason::NoFeeTier)?, promo);
            (c + f, c, f)
        }
    };
    if converted <= Decimal::ZERO {
        return Err(IneligibleReason::NotFeasible);
    }
    if converted < p.limits.min {
        return Err(IneligibleReason::BelowMin);
    }
    if p.limits.max.is_some_and(|m| converted > m) {
        return Err(IneligibleReason::AboveMax);
    }
    let rate = boosted_rate(
        rate_for(&p.rates, converted).ok_or(IneligibleReason::NoRate)?,
        promo,
    );
    let mut receive = p.vnd_rounding.apply(converted * rate) - p.fees.payout_fee_vnd;
    if let Some(pr) = promo {
        if pr.kind == PromoKind::FixedBonusVnd {
            receive += pr.value;
        }
    }
    if receive <= Decimal::ZERO {
        return Err(IneligibleReason::NotFeasible);
    }
    Ok(Core {
        pay,
        converted,
        fee,
        rate,
        receive,
    })
}

/// RECEIVE: tìm số tiền bỏ ra nhỏ nhất để người nhận nhận được ít nhất `target` VND (SRS §3.3).
pub fn receive_core(
    p: &ProductSnapshot,
    target: Decimal,
    promo: Option<&Promo>,
) -> Result<Core, IneligibleReason> {
    let cur = p.source_currency;
    let unit = cur.unit();
    let receives = |a: Decimal| {
        send_core(p, a, promo)
            .map(|c| c.receive >= target)
            .unwrap_or(false)
    };

    // Tìm cận trên bằng cách nhân đôi, rồi tìm kiếm nhị phân số tiền bỏ ra nhỏ nhất.
    let mut hi =
        cur.ceil((target / rate_for(&p.rates, Decimal::MAX).unwrap_or(Decimal::ONE)).max(unit));
    let cap = p
        .limits
        .max
        .map(|m| m * Decimal::TWO + Decimal::from(1_000_000))
        .unwrap_or(Decimal::from(10_000_000_000_i64));
    let mut tries = 0;
    while !receives(hi) {
        hi = cur.ceil(hi * Decimal::TWO);
        tries += 1;
        if hi > cap || tries > 64 {
            // Phân biệt lý do: vượt hạn mức hay không khả thi.
            return Err(match send_core(p, hi.min(cap), promo) {
                Err(e) => e,
                Ok(_) => IneligibleReason::AboveMax,
            });
        }
    }
    let pay = min_satisfying(unit, hi, unit, receives).ok_or(IneligibleReason::NotFeasible)?;
    send_core(p, pay, promo)
}

fn cost_of(core: &Core, basis: Decimal, payout_fee_vnd: Decimal, mid: Decimal) -> Cost {
    let bench = basis * mid;
    let fee_cost_vnd = (basis - core.converted) * mid + payout_fee_vnd;
    let fx_markup_vnd = core.converted * (mid - core.rate);
    let total_cost_vnd = bench - core.receive;
    let markup_pct = ((mid - core.rate) / mid * hundred()).round_dp(PCT_DP);
    let total_cost_pct = if bench.is_zero() {
        Decimal::ZERO
    } else {
        (total_cost_vnd / bench * hundred()).round_dp(PCT_DP)
    };
    Cost {
        fee_cost_vnd,
        fx_markup_vnd,
        total_cost_vnd,
        markup_pct,
        total_cost_pct,
    }
}

/// Tính kết quả cho một sản phẩm với (hoặc không với) một ưu đãi cụ thể.
pub fn quote_one(
    p: &ProductSnapshot,
    input: &CompareInput,
    mid: Option<Decimal>,
    promo: Option<&Promo>,
) -> Quote {
    let core = match input.mode {
        Mode::Send => send_core(p, input.amount, promo),
        Mode::Receive => receive_core(p, input.amount, promo),
    };
    match core {
        Ok(c) => {
            let basis = match input.mode {
                Mode::Send => input.amount,
                Mode::Receive => c.pay,
            };
            Quote {
                product_id: p.product_id.clone(),
                rank: 0,
                eligible: true,
                ineligible_reason: None,
                pay_amount: c.pay,
                converted_amount: c.converted,
                fee: c.fee,
                payout_fee_vnd: p.fees.payout_fee_vnd,
                rate: c.rate,
                receive_amount: c.receive,
                delta_vs_best: Decimal::ZERO,
                cost: mid.map(|m| cost_of(&c, basis, p.fees.payout_fee_vnd, m)),
                promo: promo.map(|pr| AppliedPromo {
                    promo_id: pr.id.clone(),
                    title: pr.title.clone(),
                    kind: pr.kind,
                    first_transfer_only: pr.new_customer_only,
                }),
            }
        }
        Err(reason) => Quote {
            product_id: p.product_id.clone(),
            rank: 0,
            eligible: false,
            ineligible_reason: Some(reason),
            pay_amount: Decimal::ZERO,
            converted_amount: Decimal::ZERO,
            fee: Decimal::ZERO,
            payout_fee_vnd: p.fees.payout_fee_vnd,
            rate: rate_for(&p.rates, Decimal::ZERO).unwrap_or_default(),
            receive_amount: Decimal::ZERO,
            delta_vs_best: Decimal::ZERO,
            cost: None,
            promo: None,
        },
    }
}

/// `a` tốt hơn `b` theo chế độ (BR-01).
fn better(mode: Mode, a: &Quote, b: &Quote) -> bool {
    match (a.eligible, b.eligible) {
        (true, false) => true,
        (false, _) => false,
        (true, true) => match mode {
            Mode::Send => a.receive_amount > b.receive_amount,
            Mode::Receive => a.pay_amount < b.pay_amount,
        },
    }
}

/// So sánh mọi sản phẩm và xếp hạng theo BR-01. Thứ hạng **không** phụ thuộc tài trợ (BR-03).
pub fn compare(
    input: &CompareInput,
    products: &[ProductSnapshot],
    mid: Option<Decimal>,
) -> Vec<Quote> {
    let mut quotes: Vec<Quote> = products
        .iter()
        .map(|p| {
            let mut best = quote_one(p, input, mid, None);
            if input.apply_promos {
                for pr in p
                    .promos
                    .iter()
                    .filter(|pr| pr.applies_to_amount(input.amount))
                {
                    let q = quote_one(p, input, mid, Some(pr));
                    if better(input.mode, &q, &best) {
                        best = q;
                    }
                }
            }
            best
        })
        .collect();

    quotes.sort_by(|a, b| {
        b.eligible
            .cmp(&a.eligible)
            .then_with(|| match input.mode {
                Mode::Send => b.receive_amount.cmp(&a.receive_amount),
                Mode::Receive => a.pay_amount.cmp(&b.pay_amount),
            })
            .then_with(|| a.product_id.cmp(&b.product_id))
    });

    let best = quotes
        .first()
        .filter(|q| q.eligible)
        .map(|q| (q.receive_amount, q.pay_amount));
    for (i, q) in quotes.iter_mut().enumerate() {
        q.rank = i + 1;
        if let (Some((bv, bp)), true) = (best, q.eligible) {
            q.delta_vs_best = match input.mode {
                Mode::Send => q.receive_amount - bv,
                Mode::Receive => bp - q.pay_amount,
            };
        }
    }
    quotes
}

// ---------------------------------------------------------------------------
// F11 — Gộp đơn và gửi lẻ (SRS §3.6)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BatchOption {
    pub transfers: u32,
    pub amount_each: Decimal,
    pub best_product_id: Option<String>,
    pub receive_each_vnd: Decimal,
    pub total_receive_vnd: Decimal,
    pub cost_each_vnd: Option<Decimal>,
    pub total_cost_vnd: Option<Decimal>,
    /// Số VND nhận thêm so với phương án đầu tiên trong danh sách (phương án gốc).
    pub saving_vs_baseline_vnd: Decimal,
}

/// So sánh các phương án chia tổng `total` thành `n` lần gửi bằng nhau (giả định tỷ giá không đổi).
pub fn batch_vs_single(
    total: Decimal,
    frequencies: &[u32],
    products: &[ProductSnapshot],
    mid: Option<Decimal>,
) -> Vec<BatchOption> {
    let Some(cur) = products.first().map(|p| p.source_currency) else {
        return Vec::new();
    };
    let mut out: Vec<BatchOption> = frequencies
        .iter()
        .filter(|&&n| n > 0)
        .map(|&n| {
            let each = cur.floor(total / Decimal::from(n));
            let input = CompareInput {
                mode: Mode::Send,
                amount: each,
                apply_promos: false,
            };
            let best = compare(&input, products, mid)
                .into_iter()
                .find(|q| q.eligible);
            let n_dec = Decimal::from(n);
            match best {
                Some(q) => {
                    let cost_each = q.cost.as_ref().map(|c| c.total_cost_vnd);
                    BatchOption {
                        transfers: n,
                        amount_each: each,
                        best_product_id: Some(q.product_id.clone()),
                        receive_each_vnd: q.receive_amount,
                        total_receive_vnd: q.receive_amount * n_dec,
                        cost_each_vnd: cost_each,
                        total_cost_vnd: cost_each.map(|c| c * n_dec),
                        saving_vs_baseline_vnd: Decimal::ZERO,
                    }
                }
                None => BatchOption {
                    transfers: n,
                    amount_each: each,
                    best_product_id: None,
                    receive_each_vnd: Decimal::ZERO,
                    total_receive_vnd: Decimal::ZERO,
                    cost_each_vnd: None,
                    total_cost_vnd: None,
                    saving_vs_baseline_vnd: Decimal::ZERO,
                },
            }
        })
        .collect();
    if let Some(base) = out.first().map(|o| o.total_receive_vnd) {
        for o in &mut out {
            o.saving_vs_baseline_vnd = o.total_receive_vnd - base;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// F20 — Quy đổi lương & tăng ca (SRS §3.11)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OvertimeLine {
    pub multiplier: Decimal,
    pub hours: Decimal,
}

/// `gross = base × (giờ thường + Σ giờ tăng ca × hệ số) + thưởng`.
pub fn gross_pay(
    base_hourly: Decimal,
    regular_hours: Decimal,
    overtime: &[OvertimeLine],
    bonus: Decimal,
) -> Decimal {
    let weighted: Decimal = overtime.iter().map(|o| o.hours * o.multiplier).sum();
    base_hourly * (regular_hours + weighted) + bonus
}

#[cfg(test)]
pub(crate) mod testkit {
    use chrono::{TimeZone, Utc};
    use domain::*;
    use rust_decimal::Decimal;

    pub fn product(id: &str, mode: FeeMode, fee: Decimal, rate: Decimal) -> ProductSnapshot {
        ProductSnapshot {
            product_id: id.to_string(),
            provider_slug: id.to_lowercase(),
            provider_name: format!("App {id}"),
            source_currency: Currency::JPY,
            pay_in: PayInMethod::BankTransfer,
            payout: PayoutMethod::VnBankAccount,
            fee_mode: mode,
            fees: FeeSchedule::flat(fee),
            rates: vec![RateTier {
                min_amount: Decimal::ZERO,
                rate,
            }],
            limits: Limits {
                min: Decimal::ONE,
                max: None,
            },
            vnd_rounding: VndRounding::Floor1,
            rate_source: RateSource::Manual,
            rate_captured_at: Utc.with_ymd_and_hms(2027, 5, 10, 3, 0, 0).unwrap(),
            promos: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testkit::product;
    use super::*;
    use domain::{FeeMode::*, FeeSchedule, FeeTier, Limits};
    use rust_decimal_macros::dec;

    fn golden_products() -> Vec<ProductSnapshot> {
        vec![
            product("A", Deducted, dec!(0), dec!(169.42)),
            product("B", Deducted, dec!(980), dec!(171.30)),
            product("C", Deducted, dec!(1500), dec!(171.90)),
            product("D", OnTop, dec!(500), dec!(171.00)),
        ]
    }

    fn send(amount: Decimal) -> CompareInput {
        CompareInput {
            mode: Mode::Send,
            amount,
            apply_promos: false,
        }
    }

    /// Bảng golden test của SRS §3.4.
    #[test]
    fn golden_table_srs_3_4() {
        let qs = compare(&send(dec!(100000)), &golden_products(), Some(dec!(172.00)));
        let order: Vec<&str> = qs.iter().map(|q| q.product_id.as_str()).collect();
        assert_eq!(order, ["D", "B", "A", "C"]);

        let expect = [
            // id, C, V, TC, fee_cost, fx
            (
                "D",
                dec!(99500),
                dec!(17014500),
                dec!(185500),
                dec!(86000),
                dec!(99500),
            ),
            (
                "B",
                dec!(99020),
                dec!(16962126),
                dec!(237874),
                dec!(168560),
                dec!(69314),
            ),
            (
                "A",
                dec!(100000),
                dec!(16942000),
                dec!(258000),
                dec!(0),
                dec!(258000),
            ),
            (
                "C",
                dec!(98500),
                dec!(16932150),
                dec!(267850),
                dec!(258000),
                dec!(9850),
            ),
        ];
        for (q, (id, c, v, tc, fc, fx)) in qs.iter().zip(expect) {
            assert_eq!(q.product_id, id);
            assert_eq!(q.converted_amount, c, "{id} C");
            assert_eq!(q.receive_amount, v, "{id} V");
            let cost = q.cost.as_ref().unwrap();
            assert_eq!(cost.total_cost_vnd, tc, "{id} TC");
            assert_eq!(cost.fee_cost_vnd, fc, "{id} fee_cost");
            assert_eq!(cost.fx_markup_vnd, fx, "{id} fx");
        }
        let b = &qs[1];
        assert_eq!(b.cost.as_ref().unwrap().markup_pct, dec!(0.4070));
        assert_eq!(b.cost.as_ref().unwrap().total_cost_pct, dec!(1.3830));
        assert_eq!(qs[2].cost.as_ref().unwrap().markup_pct, dec!(1.5000));
        assert_eq!(qs[1].delta_vs_best, -dec!(52374));
        assert_eq!(qs[0].rank, 1);
    }

    #[test]
    fn no_mid_rate_means_no_cost_breakdown() {
        let qs = compare(&send(dec!(100000)), &golden_products(), None);
        assert!(qs.iter().all(|q| q.cost.is_none()));
        assert_eq!(qs[0].product_id, "D");
    }

    #[test]
    fn limits_make_product_ineligible_and_last() {
        let mut ps = golden_products();
        ps[3].limits = Limits {
            min: dec!(1),
            max: Some(dec!(50000)),
        };
        let qs = compare(&send(dec!(100000)), &ps, Some(dec!(172)));
        let last = qs.last().unwrap();
        assert_eq!(last.product_id, "D");
        assert!(!last.eligible);
        assert_eq!(last.ineligible_reason, Some(IneligibleReason::AboveMax));
    }

    #[test]
    fn receive_mode_ranks_by_pay_ascending_and_reaches_target() {
        let input = CompareInput {
            mode: Mode::Receive,
            amount: dec!(17000000),
            apply_promos: false,
        };
        let qs = compare(&input, &golden_products(), Some(dec!(172)));
        for w in qs.windows(2) {
            assert!(w[0].pay_amount <= w[1].pay_amount);
        }
        for q in &qs {
            assert!(
                q.receive_amount >= dec!(17000000),
                "{} {}",
                q.product_id,
                q.receive_amount
            );
        }
        // D: C = ceil(17_000_000 / 171) = 99_416 → P = 99_916
        let d = qs.iter().find(|q| q.product_id == "D").unwrap();
        assert_eq!(d.converted_amount, dec!(99416));
        assert_eq!(d.pay_amount, dec!(99916));
    }

    #[test]
    fn percentage_fee_with_min_and_tiers_on_top() {
        let mut p = product("T", OnTop, dec!(0), dec!(170));
        p.fees = FeeSchedule {
            tiers: vec![
                FeeTier {
                    min_amount: dec!(0),
                    max_amount: Some(dec!(100000)),
                    fixed: dec!(0),
                    pct: dec!(0.01),
                    min_fee: Some(dec!(500)),
                    max_fee: None,
                },
                FeeTier {
                    min_amount: dec!(100000),
                    max_amount: None,
                    fixed: dec!(800),
                    pct: dec!(0),
                    min_fee: None,
                    max_fee: None,
                },
            ],
            payout_fee_vnd: dec!(0),
        };
        // A = 101_000: tier 1 gives max C = 99_999 (fee 999.99 → C + F ≤ A), tier 2 gives C = 100_200.
        let c = send_core(&p, dec!(101000), None).unwrap();
        assert_eq!(c.converted, dec!(100200));
        assert_eq!(c.fee, dec!(800));
        assert_eq!(c.pay, dec!(101000));
    }

    #[test]
    fn promos_fee_waiver_and_rate_boost() {
        let mut b = product("B", Deducted, dec!(980), dec!(171.30));
        b.promos = vec![
            Promo {
                id: "p1".into(),
                title: "Miễn phí lần đầu".into(),
                kind: PromoKind::FeeWaiver,
                value: dec!(0),
                new_customer_only: true,
                min_amount: dec!(0),
                max_amount: None,
            },
            Promo {
                id: "p2".into(),
                title: "+0,5 đ/yên".into(),
                kind: PromoKind::RateBoostAbs,
                value: dec!(0.5),
                new_customer_only: false,
                min_amount: dec!(0),
                max_amount: None,
            },
        ];
        let mut input = send(dec!(100000));
        input.apply_promos = true;
        let q = &compare(&input, &[b.clone()], Some(dec!(172)))[0];
        // Miễn phí: 100_000 × 171,30 = 17_130_000 > tăng tỷ giá: 99_020 × 171,80 = 17_011_636
        assert_eq!(q.receive_amount, dec!(17130000));
        assert_eq!(q.promo.as_ref().unwrap().promo_id, "p1");
        assert!(q.promo.as_ref().unwrap().first_transfer_only);

        input.apply_promos = false;
        let q = &compare(&input, &[b], Some(dec!(172)))[0];
        assert!(q.promo.is_none());
        assert_eq!(q.receive_amount, dec!(16962126));
    }

    #[test]
    fn rate_better_than_market_gives_negative_markup() {
        let p = product("X", Deducted, dec!(0), dec!(172.50));
        let q = &compare(&send(dec!(100000)), &[p], Some(dec!(172)))[0];
        let c = q.cost.as_ref().unwrap();
        assert!(c.fx_markup_vnd < Decimal::ZERO);
        assert!(c.markup_pct < Decimal::ZERO);
    }

    /// Ví dụ F11 trong URD: 1.200.000 ¥/năm qua App B, gửi 2 tháng/lần lợi hơn 1.007.244 đ.
    #[test]
    fn batch_example_from_urd() {
        let ps = vec![product("B", Deducted, dec!(980), dec!(171.30))];
        let opts = batch_vs_single(dec!(1200000), &[12, 6], &ps, Some(dec!(172)));
        assert_eq!(opts[0].total_cost_vnd, Some(dec!(2854488)));
        assert_eq!(opts[1].total_cost_vnd, Some(dec!(1847244)));
        assert_eq!(opts[1].saving_vs_baseline_vnd, dec!(1007244));
    }

    #[test]
    fn salary_example() {
        let g = gross_pay(
            dec!(1200),
            dec!(160),
            &[
                OvertimeLine {
                    multiplier: dec!(1.25),
                    hours: dec!(20),
                },
                OvertimeLine {
                    multiplier: dec!(1.25),
                    hours: dec!(8),
                },
            ],
            dec!(0),
        );
        assert_eq!(g, dec!(234000));
    }
}

#[cfg(test)]
mod props {
    use super::testkit::product;
    use super::*;
    use domain::{FeeMode, FeeSchedule, FeeTier};
    use proptest::prelude::*;

    fn arb_product() -> impl Strategy<Value = ProductSnapshot> {
        (0i64..3000, 0i64..200, 15000i64..18000, any::<bool>()).prop_map(
            |(fixed, pct_bp, rate_c, on_top)| {
                let mut p = product(
                    "P",
                    if on_top {
                        FeeMode::OnTop
                    } else {
                        FeeMode::Deducted
                    },
                    Decimal::from(fixed),
                    Decimal::new(rate_c, 2),
                );
                p.fees = FeeSchedule {
                    tiers: vec![FeeTier {
                        min_amount: Decimal::ZERO,
                        max_amount: None,
                        fixed: Decimal::from(fixed),
                        pct: Decimal::new(pct_bp, 4),
                        min_fee: None,
                        max_fee: None,
                    }],
                    payout_fee_vnd: Decimal::ZERO,
                };
                p
            },
        )
    }

    proptest! {
        /// Bất biến SRS §3.2: phí niêm yết + phí ẩn + phần làm tròn = tổng chi phí.
        #[test]
        fn cost_components_sum_to_total(p in arb_product(), a in 5_000i64..3_000_000, mid_c in 15000i64..18500) {
            let mid = Decimal::new(mid_c, 2);
            let q = quote_one(&p, &CompareInput { mode: Mode::Send, amount: Decimal::from(a), apply_promos: false }, Some(mid), None);
            prop_assume!(q.eligible);
            let c = q.cost.unwrap();
            let exact = q.converted_amount * q.rate;
            let rounding_loss = exact - exact.floor();
            prop_assert_eq!(c.fee_cost_vnd + c.fx_markup_vnd + rounding_loss, c.total_cost_vnd);
            prop_assert!(q.pay_amount <= Decimal::from(a));
        }

        /// Gửi nhiều hơn thì người nhận không nhận ít hơn (cùng một bậc phí).
        #[test]
        fn receive_is_monotonic_in_amount(p in arb_product(), a in 5_000i64..2_000_000, extra in 1i64..50_000) {
            let r1 = send_core(&p, Decimal::from(a), None);
            let r2 = send_core(&p, Decimal::from(a + extra), None);
            if let (Ok(x), Ok(y)) = (r1, r2) {
                prop_assert!(y.receive >= x.receive);
            }
        }

        /// RECEIVE đạt mục tiêu và là số tiền bỏ ra nhỏ nhất.
        #[test]
        fn receive_mode_is_minimal(p in arb_product(), t in 1_000_000i64..300_000_000) {
            let target = Decimal::from(t);
            if let Ok(c) = receive_core(&p, target, None) {
                prop_assert!(c.receive >= target);
                if let Ok(prev) = send_core(&p, c.pay - Decimal::ONE, None) {
                    prop_assert!(prev.receive < target);
                }
            }
        }
    }
}
