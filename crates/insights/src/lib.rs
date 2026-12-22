//! Nhãn "Gửi ngay hay chờ thêm" (SRS §3.8) và so sánh với hôm qua (SRS §3.9).
//!
//! Chỉ mô tả dữ liệu quá khứ; không dự báo (BR-13).

use rust_decimal::Decimal;
use serde::Serialize;

pub const DISCLAIMER_VI: &str =
    "Dựa trên dữ liệu quá khứ, không phải dự báo. Tỷ giá có thể tiếp tục biến động.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum TrendLabel {
    VeryGood,
    Good,
    Neutral,
    Poor,
    VeryPoor,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Trend {
    pub label: TrendLabel,
    /// Tỷ lệ số ngày trong cửa sổ có tỷ giá thấp hơn hôm nay, 0–1, 2 chữ số thập phân.
    pub percentile: Decimal,
    /// Chênh lệch so với trung bình cửa sổ, đơn vị phần trăm, 2 chữ số thập phân.
    pub deviation_pct: Decimal,
    pub window_days: usize,
    pub headline_vi: String,
}

/// Tính nhãn xu hướng từ chuỗi giá đóng cửa ngày (không gồm hôm nay) và tỷ giá hiện tại.
///
/// Trả `None` nếu có ít hơn `min_points` điểm dữ liệu.
pub fn trend(series: &[Decimal], current: Decimal, min_points: usize) -> Option<Trend> {
    if series.len() < min_points.max(1) {
        return None;
    }
    let n = Decimal::from(series.len());
    let below = Decimal::from(series.iter().filter(|&&x| x < current).count());
    let percentile = (below / n).round_dp(2);
    let mean = series.iter().copied().sum::<Decimal>() / n;
    let deviation_pct = ((current - mean) / mean * Decimal::ONE_HUNDRED).round_dp(2);

    let p = |x: i64| Decimal::new(x, 2);
    let label = if percentile >= p(80) {
        TrendLabel::VeryGood
    } else if percentile >= p(60) {
        TrendLabel::Good
    } else if percentile >= p(40) {
        TrendLabel::Neutral
    } else if percentile >= p(20) {
        TrendLabel::Poor
    } else {
        TrendLabel::VeryPoor
    };

    let days = series.len();
    let pct_days = (percentile * Decimal::ONE_HUNDRED).round_dp(0);
    let abs_dev = format_pct_vi(deviation_pct.abs());
    let headline_vi = match label {
        TrendLabel::VeryGood => format!("Tỷ giá hôm nay cao hơn {pct_days}% số ngày trong {days} ngày qua."),
        TrendLabel::Good => format!("Tỷ giá hôm nay trên mức trung bình {days} ngày (+{abs_dev}%)."),
        TrendLabel::Neutral => format!("Tỷ giá hôm nay quanh mức trung bình {days} ngày."),
        TrendLabel::Poor => format!("Tỷ giá hôm nay thấp hơn trung bình {days} ngày khoảng {abs_dev}%."),
        TrendLabel::VeryPoor => format!("Tỷ giá đang thấp trong {days} ngày qua (−{abs_dev}% so với trung bình). Nếu chưa gấp, có thể cân nhắc chờ."),
    };
    Some(Trend {
        label,
        percentile,
        deviation_pct,
        window_days: days,
        headline_vi,
    })
}

/// "Gửi hôm nay lời hơn hôm qua khoảng X đ" (SRS §3.9).
pub fn delta_headline_vi(best_today_vnd: Decimal, best_yesterday_vnd: Decimal) -> String {
    let d = best_today_vnd - best_yesterday_vnd;
    let rounded = (d.abs() / Decimal::from(1000)).round() * Decimal::from(1000);
    if rounded.is_zero() {
        "Gửi hôm nay nhận gần như bằng hôm qua.".to_string()
    } else if d > Decimal::ZERO {
        format!(
            "Gửi hôm nay lời hơn hôm qua khoảng {} đ.",
            format_int_vi(rounded)
        )
    } else {
        format!(
            "Gửi hôm nay nhận ít hơn hôm qua khoảng {} đ.",
            format_int_vi(rounded)
        )
    }
}

/// Định dạng số nguyên kiểu Việt Nam: `16962126` → `16.962.126`.
pub fn format_int_vi(x: Decimal) -> String {
    let neg = x < Decimal::ZERO;
    let digits = x.abs().round().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    if neg {
        format!("\u{2212}{out}")
    } else {
        out
    }
}

/// Định dạng phần trăm kiểu Việt Nam với 2 chữ số thập phân: `1.5` → `1,50`.
pub fn format_pct_vi(x: Decimal) -> String {
    format!("{:.2}", x.round_dp(2)).replace('.', ",")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn series() -> Vec<Decimal> {
        (0..30).map(|i| dec!(170) + Decimal::new(i, 1)).collect() // 170.0 … 172.9
    }

    #[test]
    fn needs_enough_points() {
        assert!(trend(&series()[..10], dec!(172), 20).is_none());
    }

    #[test]
    fn high_rate_is_very_good() {
        let t = trend(&series(), dec!(173), 20).unwrap();
        assert_eq!(t.label, TrendLabel::VeryGood);
        assert_eq!(t.percentile, dec!(1.00));
        assert!(t.headline_vi.contains("100%"));
    }

    #[test]
    fn low_rate_is_very_poor_and_suggests_waiting() {
        let t = trend(&series(), dec!(170.05), 20).unwrap();
        assert_eq!(t.label, TrendLabel::VeryPoor);
        assert!(t.deviation_pct < Decimal::ZERO);
        assert!(t.headline_vi.contains("có thể cân nhắc chờ"));
        assert!(!t.headline_vi.contains("sẽ"), "không dùng từ dự báo");
    }

    #[test]
    fn middle_is_neutral() {
        let t = trend(&series(), dec!(171.45), 20).unwrap();
        assert_eq!(t.label, TrendLabel::Neutral);
    }

    #[test]
    fn delta_headline() {
        assert_eq!(
            delta_headline_vi(dec!(16962126), dec!(16782000)),
            "Gửi hôm nay lời hơn hôm qua khoảng 180.000 đ."
        );
        assert!(delta_headline_vi(dec!(100), dec!(400)).contains("gần như bằng"));
    }

    #[test]
    fn vietnamese_number_format() {
        assert_eq!(format_int_vi(dec!(16962126)), "16.962.126");
        assert_eq!(format_int_vi(dec!(950)), "950");
        assert_eq!(format_int_vi(dec!(-20126)), "\u{2212}20.126");
        assert_eq!(format_pct_vi(dec!(1.5)), "1,50");
    }
}
