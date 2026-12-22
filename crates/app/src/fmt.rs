//! Định dạng số và thời gian theo quy chuẩn thiết kế §10.

use chrono::{DateTime, Datelike, Utc, Weekday};
use chrono_tz::Tz;
use domain::Currency;
use insights::format_int_vi;
use rust_decimal::Decimal;

/// `16962126` → `16.962.126 đ`
pub fn vnd(x: Decimal) -> String {
    format!("{}\u{202F}đ", format_int_vi(x))
}

/// Ước lượng làm tròn nghìn: `168560` → `~169.000 đ`
pub fn approx_vnd(x: Decimal) -> String {
    let k = Decimal::from(1000);
    format!("~{}", vnd((x / k).round() * k))
}

/// Số có phần thập phân kiểu Việt Nam: `171.3` (dp=2) → `171,30`
pub fn decimal_vi(x: Decimal, dp: u32) -> String {
    let s = format!("{:.*}", dp as usize, x.round_dp(dp));
    let (int_part, frac) = match s.split_once('.') {
        Some((i, f)) => (i.to_string(), Some(f.to_string())),
        None => (s.clone(), None),
    };
    let neg = int_part.starts_with('-');
    let digits = int_part.trim_start_matches('-');
    let int_fmt = format_int_vi(digits.parse::<Decimal>().unwrap_or_default());
    let sign = if neg { "\u{2212}" } else { "" };
    match frac {
        Some(f) => format!("{sign}{int_fmt},{f}"),
        None => format!("{sign}{int_fmt}"),
    }
}

/// Ngoại tệ: `100000 JPY` → `100.000 ¥`, `1234.5 USD` → `1.234,50 US$`
pub fn foreign(x: Decimal, cur: Currency) -> String {
    format!(
        "{}\u{202F}{}",
        decimal_vi(x, cur.minor_units()),
        cur.symbol()
    )
}

pub fn rate(x: Decimal) -> String {
    decimal_vi(x, 2)
}

pub fn pct(x: Decimal) -> String {
    format!("{}%", decimal_vi(x, 2))
}

fn weekday_vi(w: Weekday) -> &'static str {
    match w {
        Weekday::Mon => "thứ Hai",
        Weekday::Tue => "thứ Ba",
        Weekday::Wed => "thứ Tư",
        Weekday::Thu => "thứ Năm",
        Weekday::Fri => "thứ Sáu",
        Weekday::Sat => "thứ Bảy",
        Weekday::Sun => "Chủ nhật",
    }
}

/// `12:40 thứ Hai 21/06` theo múi giờ `tz`.
pub fn when(t: DateTime<Utc>, tz: Tz) -> String {
    let l = t.with_timezone(&tz);
    format!(
        "{} {} {:02}/{:02}",
        l.format("%H:%M"),
        weekday_vi(l.weekday()),
        l.day(),
        l.month()
    )
}

/// Dạng ngắn cho thẻ kết quả: `09:00 hôm nay`, `09:00 mai`, `09:00 T4 23/12`.
pub fn when_short(t: DateTime<Utc>, now: DateTime<Utc>, tz: Tz) -> String {
    let l = t.with_timezone(&tz);
    let days = (l.date_naive() - now.with_timezone(&tz).date_naive()).num_days();
    let day = match days {
        0 => "hôm nay".to_string(),
        1 => "mai".to_string(),
        _ => {
            let w = match l.weekday() {
                Weekday::Sun => "CN".to_string(),
                w => format!("T{}", w.number_from_monday() + 1),
            };
            format!("{w} {:02}/{:02}", l.day(), l.month())
        }
    };
    format!("{} {day}", l.format("%H:%M"))
}

/// "Cập nhật 12 phút trước"
pub fn ago(t: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let m = (now - t).num_minutes().max(0);
    if m < 1 {
        "vừa cập nhật".into()
    } else if m < 60 {
        format!("cập nhật {m} phút trước")
    } else if m < 60 * 48 {
        format!("cập nhật {} giờ trước", m / 60)
    } else {
        format!("cập nhật {} ngày trước", m / 60 / 24)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use rust_decimal_macros::dec;

    #[test]
    fn formats() {
        assert_eq!(vnd(dec!(16962126)), "16.962.126\u{202F}đ");
        assert_eq!(approx_vnd(dec!(168560)), "~169.000\u{202F}đ");
        assert_eq!(rate(dec!(171.3)), "171,30");
        assert_eq!(pct(dec!(0.4070)), "0,41%");
        assert_eq!(foreign(dec!(100000), Currency::JPY), "100.000\u{202F}¥");
        assert_eq!(foreign(dec!(1234.5), Currency::USD), "1.234,50\u{202F}US$");
        assert_eq!(decimal_vi(dec!(-1.5), 2), "\u{2212}1,50");
        let t = Utc.with_ymd_and_hms(2027, 6, 21, 3, 40, 0).unwrap();
        assert_eq!(when(t, chrono_tz::Asia::Tokyo), "12:40 thứ Hai 21/06");
    }

    #[test]
    fn when_short_relative_days() {
        let vn = chrono_tz::Asia::Ho_Chi_Minh;
        // 2026-12-22 là thứ Ba; 10:00 giờ VN.
        let now = Utc.with_ymd_and_hms(2026, 12, 22, 3, 0, 0).unwrap();
        let h = chrono::Duration::hours;
        assert_eq!(when_short(now + h(2), now, vn), "12:00 hôm nay");
        assert_eq!(when_short(now + h(23), now, vn), "09:00 mai");
        assert_eq!(when_short(now + h(47), now, vn), "09:00 T5 24/12");
        assert_eq!(when_short(now + h(119), now, vn), "09:00 CN 27/12");
    }
}
