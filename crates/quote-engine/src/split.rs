//! F12 — Tối ưu chia luồng cho khoản tiền lớn (SRS §3.7).
//!
//! Chia tổng `A` thành tối đa `K` giao dịch (mỗi giao dịch là một sản phẩm, một sản phẩm có thể
//! dùng nhiều lần) để tối đa tổng VND thực nhận. Giải bằng quy hoạch động trên lưới rời rạc.

use crate::send_core;
use domain::ProductSnapshot;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SplitPart {
    pub product_id: String,
    pub amount: Decimal,
    pub receive: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SplitPlan {
    pub parts: Vec<SplitPart>,
    pub total_receive: Decimal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SplitResult {
    /// Phương án gửi 1 lần tốt nhất.
    pub single_best: Option<SplitPlan>,
    /// Phương án tốt nhất cho từng số phần 2..=K (chỉ những số phần khả thi).
    pub plans: Vec<SplitPlan>,
    /// Có nên gợi ý chia hay không (BR-17).
    pub suggest_split: bool,
    /// Lợi ích của phương án tốt nhất so với gửi 1 lần (VND).
    pub gain_vs_single: Decimal,
    /// Bước lưới đã dùng (đơn vị ngoại tệ).
    pub step: Decimal,
}

/// Giá trị tốt nhất khi gửi đúng `x` qua một sản phẩm bất kỳ.
fn best_single(products: &[ProductSnapshot], x: Decimal) -> Option<(usize, Decimal)> {
    products
        .iter()
        .enumerate()
        .filter_map(|(i, p)| send_core(p, x, None).ok().map(|c| (i, c.receive)))
        .max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
}

struct Grid {
    step: Decimal,
    n: usize,
    remainder: Decimal,
    /// `best[k]` = (chỉ số sản phẩm, VND) khi gửi `k × step` trong 1 giao dịch.
    best: Vec<Option<(usize, Decimal)>>,
}

fn build_grid(amount: Decimal, products: &[ProductSnapshot], max_grid: usize) -> Option<Grid> {
    let cur = products.first()?.source_currency;
    let unit = cur.unit();
    let max_grid = Decimal::from(max_grid.max(1));
    let units = (amount / unit).floor();
    let step = if units <= max_grid {
        unit
    } else {
        cur.ceil(amount / max_grid)
    };
    let n = (amount / step).floor().to_usize()?;
    let remainder = amount - Decimal::from(n) * step;
    let best = (0..=n)
        .map(|k| {
            if k == 0 {
                None
            } else {
                best_single(products, Decimal::from(k) * step)
            }
        })
        .collect();
    Some(Grid {
        step,
        n,
        remainder,
        best,
    })
}

fn make_plan(products: &[ProductSnapshot], amounts: &[Decimal]) -> Option<SplitPlan> {
    let mut parts = Vec::with_capacity(amounts.len());
    for &a in amounts {
        let (i, v) = best_single(products, a)?;
        parts.push(SplitPart {
            product_id: products[i].product_id.clone(),
            amount: a,
            receive: v,
        });
    }
    let total_receive = parts.iter().map(|p| p.receive).sum();
    Some(SplitPlan {
        parts,
        total_receive,
    })
}

/// Cộng phần dư của lưới vào phần nào cho tổng lớn nhất.
fn place_remainder(
    products: &[ProductSnapshot],
    amounts: Vec<Decimal>,
    remainder: Decimal,
) -> Option<SplitPlan> {
    if remainder.is_zero() {
        return make_plan(products, &amounts);
    }
    (0..amounts.len())
        .filter_map(|i| {
            let mut a = amounts.clone();
            a[i] += remainder;
            make_plan(products, &a)
        })
        .max_by(|x, y| x.total_receive.cmp(&y.total_receive))
}

/// Quy hoạch động: `g[j][a]` = tổng VND lớn nhất khi chia `a` bước thành đúng `j` phần.
pub fn split_transfer(
    amount: Decimal,
    products: &[ProductSnapshot],
    mid: Option<Decimal>,
    max_parts: usize,
    max_grid: usize,
) -> SplitResult {
    let empty = SplitResult {
        single_best: None,
        plans: vec![],
        suggest_split: false,
        gain_vs_single: Decimal::ZERO,
        step: Decimal::ZERO,
    };
    let Some(grid) = build_grid(amount, products, max_grid) else {
        return empty;
    };
    let (n, k_max) = (grid.n, max_parts.clamp(1, 3));
    if n == 0 {
        return SplitResult {
            step: grid.step,
            ..empty
        };
    }

    let mut g: Vec<Vec<Option<Decimal>>> = vec![vec![None; n + 1]; k_max + 1];
    let mut choice: Vec<Vec<usize>> = vec![vec![0; n + 1]; k_max + 1];
    g[0][0] = Some(Decimal::ZERO);
    for j in 1..=k_max {
        for a in 1..=n {
            let mut best: Option<Decimal> = None;
            for b in 1..=a {
                let (Some(prev), Some((_, v))) = (g[j - 1][a - b], grid.best[b]) else {
                    continue;
                };
                let cand = prev + v;
                if best.is_none_or(|x| cand > x) {
                    best = Some(cand);
                    choice[j][a] = b;
                }
            }
            g[j][a] = best;
        }
    }

    let reconstruct = |j: usize| -> Option<Vec<Decimal>> {
        g[j][n]?;
        let (mut a, mut out) = (n, Vec::with_capacity(j));
        for jj in (1..=j).rev() {
            let b = choice[jj][a];
            out.push(Decimal::from(b) * grid.step);
            a -= b;
        }
        out.sort_by(|x, y| y.cmp(x));
        Some(out)
    };

    let single_best = reconstruct(1).and_then(|a| place_remainder(products, a, grid.remainder));
    let plans: Vec<SplitPlan> = (2..=k_max)
        .filter_map(|j| reconstruct(j).and_then(|a| place_remainder(products, a, grid.remainder)))
        .collect();

    let single_total = single_best
        .as_ref()
        .map(|p| p.total_receive)
        .unwrap_or_default();
    let best_total = plans
        .iter()
        .map(|p| p.total_receive)
        .max()
        .unwrap_or(single_total)
        .max(single_total);
    let gain = best_total - single_total;
    let bench = mid.map(|m| amount * m).unwrap_or(single_total);
    let threshold = Decimal::from(50_000).max(bench * Decimal::new(1, 3));
    let suggest_split = !plans.is_empty() && gain >= threshold;

    SplitResult {
        single_best,
        plans,
        suggest_split,
        gain_vs_single: gain,
        step: grid.step,
    }
}

/// Đối chứng vét cạn trên cùng lưới: trả tổng VND tốt nhất với tối đa `max_parts` phần.
/// Chỉ dùng cho số tiền nhỏ (kiểm thử, `?verify=brute`).
pub fn split_brute_force(
    amount: Decimal,
    products: &[ProductSnapshot],
    max_parts: usize,
    max_grid: usize,
) -> Option<Decimal> {
    let grid = build_grid(amount, products, max_grid)?;
    if !grid.remainder.is_zero() || grid.n > 60 {
        return None;
    }
    fn go(
        rest: usize,
        parts_left: usize,
        min_b: usize,
        best: &[Option<(usize, Decimal)>],
    ) -> Option<Decimal> {
        if rest == 0 {
            return Some(Decimal::ZERO);
        }
        if parts_left == 0 {
            return None;
        }
        // Liệt kê các phần theo thứ tự không giảm để tránh hoán vị trùng.
        (min_b..=rest)
            .filter_map(|b| {
                let (_, v) = best[b]?;
                go(rest - b, parts_left - 1, b, best).map(|r| r + v)
            })
            .max()
    }
    go(grid.n, max_parts.clamp(1, 3), 1, &grid.best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::product;
    use domain::{FeeMode, FeeSchedule, FeeTier, Limits};
    use proptest::prelude::*;
    use rust_decimal_macros::dec;

    #[test]
    fn splitting_beats_single_when_limit_forces_expensive_channel() {
        // Kênh rẻ chỉ cho tối đa 1.000.000 ¥ mỗi lần; kênh đắt không giới hạn.
        let mut cheap = product("CHEAP", FeeMode::Deducted, dec!(500), dec!(171.80));
        cheap.limits = Limits {
            min: dec!(1),
            max: Some(dec!(1000000)),
        };
        let pricey = product("PRICEY", FeeMode::Deducted, dec!(500), dec!(169.00));
        let r = split_transfer(dec!(2000000), &[cheap, pricey], Some(dec!(172)), 3, 400);
        let single = r.single_best.as_ref().unwrap();
        assert_eq!(single.parts[0].product_id, "PRICEY");
        let two = &r.plans[0];
        assert_eq!(two.parts.len(), 2);
        assert!(two.parts.iter().all(|p| p.product_id == "CHEAP"));
        assert_eq!(
            two.parts.iter().map(|p| p.amount).sum::<Decimal>(),
            dec!(2000000)
        );
        assert!(r.suggest_split);
        assert!(r.gain_vs_single > dec!(5000000));
    }

    #[test]
    fn no_split_suggested_when_single_is_best() {
        let p = product("ONLY", FeeMode::Deducted, dec!(980), dec!(171.30));
        let r = split_transfer(dec!(300000), &[p], Some(dec!(172)), 3, 400);
        assert!(!r.suggest_split);
        assert_eq!(r.single_best.unwrap().parts.len(), 1);
    }

    fn arb_products() -> impl Strategy<Value = Vec<ProductSnapshot>> {
        prop::collection::vec(
            (
                0i64..30,
                0i64..300,
                16000i64..17500,
                0i64..40,
                any::<bool>(),
            ),
            1..5,
        )
        .prop_map(|v| {
            v.into_iter()
                .enumerate()
                .map(|(i, (fixed, pct_bp, rate_c, max_units, on_top))| {
                    let mut p = product(
                        &format!("P{i}"),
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
                    if max_units > 5 {
                        p.limits.max = Some(Decimal::from(max_units));
                    }
                    p
                })
                .collect()
        })
    }

    proptest! {
        /// DP cho kết quả trùng vét cạn trên bộ test nhỏ (NFR-07).
        #[test]
        fn dp_matches_brute_force(ps in arb_products(), amount in 1i64..=60, k in 1usize..=3) {
            let a = Decimal::from(amount);
            let dp = split_transfer(a, &ps, None, k, 400);
            let dp_best = dp.plans.iter().map(|p| p.total_receive).chain(dp.single_best.iter().map(|p| p.total_receive)).max();
            let brute = split_brute_force(a, &ps, k, 400);
            prop_assert_eq!(dp_best, brute);
        }
    }
}
