//! Ước tính thời điểm tiền về (SRS §3.10). Hàm thuần: thời điểm hiện tại được truyền vào.

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use chrono_tz::Tz;
use domain::SpeedClass;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Múi giờ Việt Nam.
pub const VN_TZ: Tz = chrono_tz::Asia::Ho_Chi_Minh;

/// Lịch xử lý của một sản phẩm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductSchedule {
    /// Múi giờ nước gửi, ví dụ `Asia/Tokyo`.
    pub source_tz: Tz,
    /// Giờ chốt nhận lệnh trong ngày (giờ nước gửi). `None` = nhận lệnh cả ngày.
    pub cutoff_local: Option<NaiveTime>,
    /// Giờ bắt đầu xử lý của ngày làm việc kế tiếp (giờ nước gửi).
    pub processing_start_local: NaiveTime,
    /// Nhà cung cấp có xử lý vào cuối tuần/ngày lễ của nước gửi không.
    pub operates_weekend_source: bool,
    /// Đối tác chi trả tại VN có giải ngân vào cuối tuần/ngày lễ VN không.
    pub operates_weekend_payout: bool,
    /// Khung giờ giải ngân tại VN (dùng khi không giải ngân 24/7).
    pub payout_open_vn: NaiveTime,
    pub payout_close_vn: NaiveTime,
    /// Thời gian xử lý thường gặp (trung vị) và chậm (phân vị 90), tính bằng phút.
    pub processing_minutes_p50: i64,
    pub processing_minutes_p90: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Explanation {
    /// Xử lý bình thường.
    Normal,
    /// Gửi sau giờ chốt, xử lý từ ngày làm việc kế tiếp.
    AfterCutoff,
    /// Hôm nay là cuối tuần/ngày lễ ở nước gửi.
    SourceNonBusinessDay,
    /// Rơi vào cuối tuần/ngày lễ hoặc ngoài giờ giải ngân ở VN, dời sang giờ mở cửa kế tiếp.
    PayoutNextBusinessDay,
}

impl Explanation {
    /// Câu giải thích tiếng Việt cho người dùng.
    pub fn message_vi(self) -> &'static str {
        match self {
            Explanation::Normal => "Kênh này thường xử lý ngay trong khung giờ hiện tại.",
            Explanation::AfterCutoff => "Đã qua giờ chốt hôm nay, lệnh sẽ được xử lý vào ngày làm việc kế tiếp.",
            Explanation::SourceNonBusinessDay => "Hôm nay nhà cung cấp nghỉ, lệnh sẽ được xử lý vào ngày làm việc kế tiếp.",
            Explanation::PayoutNextBusinessDay => "Ngân hàng/đối tác tại Việt Nam nghỉ, tiền thường về vào giờ mở cửa của ngày làm việc kế tiếp.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Eta {
    pub earliest: DateTime<Utc>,
    pub latest: DateTime<Utc>,
    pub delayed_by_holiday: bool,
    pub explanation: Explanation,
    pub speed_class: SpeedClass,
}

/// Ngày nghỉ: thứ Bảy, Chủ nhật hoặc nằm trong danh sách ngày lễ.
pub fn is_non_business(d: NaiveDate, holidays: &HashSet<NaiveDate>) -> bool {
    matches!(d.weekday(), Weekday::Sat | Weekday::Sun) || holidays.contains(&d)
}

fn next_business_day(mut d: NaiveDate, holidays: &HashSet<NaiveDate>) -> NaiveDate {
    loop {
        d = d.succ_opt().expect("date overflow");
        if !is_non_business(d, holidays) {
            return d;
        }
    }
}

fn at(tz: Tz, d: NaiveDate, t: NaiveTime) -> DateTime<Utc> {
    tz.from_local_datetime(&d.and_time(t))
        .earliest()
        .expect("valid local time")
        .with_timezone(&Utc)
}

/// Dời thời điểm `t` vào khung giờ giải ngân VN nếu cần. Trả về (thời điểm, có bị dời không).
fn fit_payout(
    t: DateTime<Utc>,
    s: &ProductSchedule,
    vn_holidays: &HashSet<NaiveDate>,
) -> (DateTime<Utc>, bool) {
    if s.operates_weekend_payout {
        return (t, false);
    }
    let local = t.with_timezone(&VN_TZ);
    let (d, time) = (local.date_naive(), local.time());
    if !is_non_business(d, vn_holidays) {
        if time < s.payout_open_vn {
            return (at(VN_TZ, d, s.payout_open_vn), true);
        }
        if time < s.payout_close_vn {
            return (t, false);
        }
    }
    (
        at(VN_TZ, next_business_day(d, vn_holidays), s.payout_open_vn),
        true,
    )
}

/// Phân loại tốc độ theo ETA thực tế tại thời điểm truy vấn (FR-FLT-003).
fn classify(submitted: DateTime<Utc>, latest: DateTime<Utc>) -> SpeedClass {
    if latest - submitted <= Duration::minutes(15) {
        SpeedClass::Instant
    } else if latest.with_timezone(&VN_TZ).date_naive()
        == submitted.with_timezone(&VN_TZ).date_naive()
    {
        SpeedClass::SameDay
    } else {
        SpeedClass::OneToThreeDays
    }
}

/// Ước tính thời điểm tiền về cho lệnh gửi lúc `submitted_at`.
pub fn estimate(
    submitted_at: DateTime<Utc>,
    s: &ProductSchedule,
    source_holidays: &HashSet<NaiveDate>,
    vn_holidays: &HashSet<NaiveDate>,
) -> Eta {
    let local = submitted_at.with_timezone(&s.source_tz);
    let (d, time) = (local.date_naive(), local.time());

    let mut explanation = Explanation::Normal;
    let start = if !s.operates_weekend_source && is_non_business(d, source_holidays) {
        explanation = Explanation::SourceNonBusinessDay;
        at(
            s.source_tz,
            next_business_day(d, source_holidays),
            s.processing_start_local,
        )
    } else if s.cutoff_local.is_some_and(|c| time >= c) {
        explanation = Explanation::AfterCutoff;
        let next = if s.operates_weekend_source {
            d.succ_opt().expect("date")
        } else {
            next_business_day(d, source_holidays)
        };
        at(s.source_tz, next, s.processing_start_local)
    } else {
        submitted_at
    };

    let (earliest, moved1) = fit_payout(
        start + Duration::minutes(s.processing_minutes_p50),
        s,
        vn_holidays,
    );
    let (latest, moved2) = fit_payout(
        start + Duration::minutes(s.processing_minutes_p90),
        s,
        vn_holidays,
    );
    if (moved1 || moved2) && explanation == Explanation::Normal {
        explanation = Explanation::PayoutNextBusinessDay;
    }
    Eta {
        earliest,
        latest: latest.max(earliest),
        delayed_by_holiday: explanation != Explanation::Normal,
        explanation,
        speed_class: classify(submitted_at, latest.max(earliest)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sched() -> ProductSchedule {
        ProductSchedule {
            source_tz: chrono_tz::Asia::Tokyo,
            cutoff_local: Some(NaiveTime::from_hms_opt(15, 0, 0).unwrap()),
            processing_start_local: NaiveTime::from_hms_opt(9, 0, 0).unwrap(),
            operates_weekend_source: true,
            operates_weekend_payout: false,
            payout_open_vn: NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
            payout_close_vn: NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
            processing_minutes_p50: 5,
            processing_minutes_p90: 15,
        }
    }

    fn jst(y: i32, m: u32, d: u32, h: u32, mi: u32) -> DateTime<Utc> {
        chrono_tz::Asia::Tokyo
            .with_ymd_and_hms(y, m, d, h, mi, 0)
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn weekday_morning_is_instant() {
        // Thứ Hai 21/06/2027 10:00 JST = 08:00 giờ VN → nằm trong giờ giải ngân.
        let e = estimate(
            jst(2027, 6, 21, 10, 0),
            &sched(),
            &HashSet::new(),
            &HashSet::new(),
        );
        assert_eq!(e.explanation, Explanation::Normal);
        assert_eq!(e.speed_class, SpeedClass::Instant);
        assert_eq!(e.latest, jst(2027, 6, 21, 10, 15));
    }

    #[test]
    fn saturday_night_arrives_monday_morning_vn() {
        // Thứ Bảy 19/06/2027 21:00 JST: qua giờ chốt → xử lý Chủ nhật 09:00 JST (07:00 VN)
        // nhưng VN không giải ngân cuối tuần → 08:00 thứ Hai 21/06 giờ VN.
        let e = estimate(
            jst(2027, 6, 19, 21, 0),
            &sched(),
            &HashSet::new(),
            &HashSet::new(),
        );
        let monday_8_vn = VN_TZ
            .with_ymd_and_hms(2027, 6, 21, 8, 0, 0)
            .unwrap()
            .with_timezone(&Utc);
        assert_eq!(e.earliest, monday_8_vn);
        assert_eq!(e.latest, monday_8_vn);
        assert!(e.delayed_by_holiday);
        assert_eq!(e.explanation, Explanation::AfterCutoff);
        assert_eq!(e.speed_class, SpeedClass::OneToThreeDays);
    }

    #[test]
    fn vietnamese_holiday_postpones_payout() {
        // 02/09/2027 (Quốc khánh, thứ Năm) 10:00 JST → giải ngân 08:00 ngày 03/09 giờ VN.
        let vn: HashSet<NaiveDate> = [NaiveDate::from_ymd_opt(2027, 9, 2).unwrap()].into();
        let e = estimate(jst(2027, 9, 2, 10, 0), &sched(), &HashSet::new(), &vn);
        assert_eq!(e.explanation, Explanation::PayoutNextBusinessDay);
        assert_eq!(
            e.earliest,
            VN_TZ
                .with_ymd_and_hms(2027, 9, 3, 8, 0, 0)
                .unwrap()
                .with_timezone(&Utc)
        );
    }

    #[test]
    fn source_closed_on_weekend() {
        let mut s = sched();
        s.operates_weekend_source = false;
        s.operates_weekend_payout = true;
        let e = estimate(
            jst(2027, 6, 19, 11, 0),
            &s,
            &HashSet::new(),
            &HashSet::new(),
        );
        assert_eq!(e.explanation, Explanation::SourceNonBusinessDay);
        assert_eq!(e.earliest, jst(2027, 6, 21, 9, 5));
    }
}
