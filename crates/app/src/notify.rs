//! Thông báo (FR-NTF), cảnh báo tỷ giá (FR-ALR, BR-12), nhắc gửi (FR-RMD), bot Telegram.

use crate::db;
use crate::fmt;
use crate::mailer;
use crate::state::AppState;
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Timelike, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::FromRow;
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Outbox
// ---------------------------------------------------------------------------

/// Xếp một thông báo vào hàng đợi cho mọi kênh `channels` của người dùng.
pub async fn enqueue(
    st: &AppState,
    user_id: Uuid,
    channels: &[String],
    subject: &str,
    body: &str,
) -> anyhow::Result<usize> {
    let mut n = 0;
    for ch in channels {
        let address: Option<(String,)> = match ch.as_str() {
            "EMAIL" => sqlx::query_as("select email from users where id = $1").bind(user_id).fetch_optional(&st.pool).await?,
            "TELEGRAM" => sqlx::query_as("select address from notification_channels where user_id = $1 and kind = 'TELEGRAM' and status = 'CONNECTED'").bind(user_id).fetch_optional(&st.pool).await?,
            _ => None,
        };
        if let Some((address,)) = address {
            sqlx::query("insert into notifications (user_id, kind, address, subject, body) values ($1, $2, $3, $4, $5)")
                .bind(user_id)
                .bind(ch)
                .bind(address)
                .bind(subject)
                .bind(body)
                .execute(&st.pool)
                .await?;
            n += 1;
        }
    }
    Ok(n)
}

#[derive(FromRow)]
struct Pending {
    id: i64,
    kind: String,
    address: String,
    subject: String,
    body: String,
    attempts: i32,
}

pub async fn telegram_send(st: &AppState, chat_id: &str, text: &str) -> anyhow::Result<()> {
    let token = st
        .config
        .telegram_bot_token
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("chưa cấu hình TELEGRAM_BOT_TOKEN"))?;
    let res = st
        .http
        .post(format!("https://api.telegram.org/bot{token}/sendMessage"))
        .json(&serde_json::json!({ "chat_id": chat_id, "text": text, "disable_web_page_preview": true }))
        .send()
        .await?;
    if !res.status().is_success() {
        let status = res.status();
        let body = res.text().await.unwrap_or_default();
        anyhow::bail!(
            "Telegram {status}: {}",
            body.chars().take(200).collect::<String>()
        );
    }
    Ok(())
}

/// Gửi các thông báo đang chờ; thử lại theo backoff mũ, tối đa 5 lần (FR-NTF-004).
pub async fn dispatch(st: &AppState) -> anyhow::Result<usize> {
    let batch = sqlx::query_as::<_, Pending>(
        "select id, kind, address, subject, body, attempts from notifications
         where status = 'PENDING' and next_attempt_at <= now() order by id limit 20",
    )
    .fetch_all(&st.pool)
    .await?;
    let mut sent = 0;
    for n in batch {
        let result = match n.kind.as_str() {
            "TELEGRAM" => telegram_send(st, &n.address, &n.body).await,
            "EMAIL" => match mailer::send(st, &n.address, &n.subject, &n.body).await {
                Ok(true) => Ok(()),
                Ok(false) => Err(anyhow::anyhow!("SMTP chưa cấu hình")),
                Err(e) => Err(e),
            },
            other => Err(anyhow::anyhow!("kênh không hỗ trợ: {other}")),
        };
        match result {
            Ok(()) => {
                sqlx::query("update notifications set status = 'SENT', sent_at = now(), attempts = attempts + 1 where id = $1").bind(n.id).execute(&st.pool).await?;
                sent += 1;
            }
            Err(e) => {
                let attempts = n.attempts + 1;
                let status = if attempts >= 5 { "FAILED" } else { "PENDING" };
                tracing::warn!(id = n.id, kind = %n.kind, error = %e, "gửi thông báo lỗi");
                sqlx::query("update notifications set status = $2, attempts = $3, error = $4, next_attempt_at = now() + make_interval(mins => $5) where id = $1")
                    .bind(n.id)
                    .bind(status)
                    .bind(attempts)
                    .bind(e.to_string())
                    .bind(2_i32.pow(u32::try_from(attempts).unwrap_or(1).min(10)))
                    .execute(&st.pool)
                    .await?;
            }
        }
    }
    Ok(sent)
}

// ---------------------------------------------------------------------------
// Cảnh báo tỷ giá
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, FromRow)]
pub struct AlertRow {
    pub id: Uuid,
    pub user_id: Uuid,
    pub kind: String,
    pub pair: String,
    pub corridor_code: String,
    pub threshold: Option<Decimal>,
    pub send_amount: Option<Decimal>,
    pub channels: Vec<String>,
    pub mode: String,
    pub quiet_start: Option<NaiveTime>,
    pub quiet_end: Option<NaiveTime>,
    pub armed: bool,
    pub last_triggered_at: Option<DateTime<Utc>>,
    pub timezone: String,
}

pub fn in_quiet_hours(
    now_local: NaiveTime,
    start: Option<NaiveTime>,
    end: Option<NaiveTime>,
) -> bool {
    match (start, end) {
        (Some(s), Some(e)) if s <= e => now_local >= s && now_local < e,
        (Some(s), Some(e)) => now_local >= s || now_local < e, // qua nửa đêm, ví dụ 23:00–07:00
        _ => false,
    }
}

/// Điều kiện cảnh báo và điều kiện "nạp lại" (hysteresis 0,1% — BR-12).
fn condition(kind: &str, value: Decimal, threshold: Decimal) -> (bool, bool) {
    let band = threshold * Decimal::new(1, 3);
    match kind {
        "MID_RATE_ABOVE" | "RECEIVE_AMOUNT_ABOVE" | "CHANGE_PCT_24H" => {
            (value >= threshold, value < threshold - band)
        }
        "MID_RATE_BELOW" => (value <= threshold, value > threshold + band),
        _ => (false, true),
    }
}

/// Đánh giá mọi cảnh báo đang bật sau khi có tỷ giá mới (FR-ALR-003).
pub async fn evaluate_alerts(st: &AppState, now: DateTime<Utc>) -> anyhow::Result<usize> {
    let alerts = sqlx::query_as::<_, AlertRow>(
        "select a.id, a.user_id, a.kind, a.pair, a.corridor_code, a.threshold, a.send_amount, a.channels, a.mode,
                a.quiet_start, a.quiet_end, a.armed, a.last_triggered_at, u.timezone
         from alerts a join users u on u.id = a.user_id where a.status = 'ACTIVE'",
    )
    .fetch_all(&st.pool)
    .await?;
    let mut fired = 0;
    for a in alerts {
        let Some(mid) = db::latest_mid(&st.pool, &a.pair).await? else {
            continue;
        };
        let threshold = a.threshold.unwrap_or_default();
        let (value, value_text) = match a.kind.as_str() {
            "MID_RATE_ABOVE" | "MID_RATE_BELOW" => (
                mid.rate,
                format!("1 {} = {} đ", &a.pair[..3], fmt::rate(mid.rate)),
            ),
            "RECEIVE_AMOUNT_ABOVE" => {
                let Some(c) = db::corridor(&st.pool, &a.corridor_code).await? else {
                    continue;
                };
                let (products, _) = db::load_products(&st.pool, &c, now).await?;
                let snaps: Vec<_> = products.into_iter().map(|p| p.snapshot).collect();
                let input = quote_engine::CompareInput {
                    mode: quote_engine::Mode::Send,
                    amount: a.send_amount.unwrap_or_default(),
                    apply_promos: false,
                };
                let best = quote_engine::compare(&input, &snaps, Some(mid.rate))
                    .into_iter()
                    .find(|q| q.eligible);
                match best {
                    Some(q) => {
                        let name = snaps
                            .iter()
                            .find(|p| p.product_id == q.product_id)
                            .map(|p| p.provider_name.clone())
                            .unwrap_or_default();
                        (
                            q.receive_amount,
                            format!(
                                "Gửi {} → nhận {} qua {name}",
                                fmt::foreign(a.send_amount.unwrap_or_default(), c.currency()),
                                fmt::vnd(q.receive_amount)
                            ),
                        )
                    }
                    None => continue,
                }
            }
            "CHANGE_PCT_24H" => {
                let prev: Option<(Decimal,)> = sqlx::query_as("select rate from mid_rates where pair = $1 and captured_at <= $2 order by captured_at desc limit 1")
                    .bind(&a.pair)
                    .bind(mid.captured_at - Duration::hours(24))
                    .fetch_optional(&st.pool)
                    .await?;
                let Some((p,)) = prev else { continue };
                let pct = ((mid.rate - p) / p * Decimal::ONE_HUNDRED)
                    .abs()
                    .round_dp(2);
                (
                    pct,
                    format!(
                        "Tỷ giá đổi {}% trong 24 giờ (hiện {})",
                        fmt::decimal_vi(pct, 2),
                        fmt::rate(mid.rate)
                    ),
                )
            }
            "TREND_VERY_GOOD" => {
                let t = crate::service::trend(st, &a.pair, 30, now)
                    .await
                    .ok()
                    .flatten();
                let good = t
                    .as_ref()
                    .is_some_and(|t| t.label == insights::TrendLabel::VeryGood);
                (
                    if good { Decimal::ONE } else { Decimal::ZERO },
                    t.map(|t| t.headline_vi).unwrap_or_default(),
                )
            }
            _ => continue,
        };
        let threshold = if a.kind == "TREND_VERY_GOOD" {
            Decimal::ONE
        } else {
            threshold
        };
        let (hit, rearm) = condition(&a.kind, value, threshold);
        if !hit {
            if !a.armed && rearm {
                sqlx::query("update alerts set armed = true where id = $1")
                    .bind(a.id)
                    .execute(&st.pool)
                    .await?;
            }
            continue;
        }
        if !a.armed {
            continue;
        }
        let tz: chrono_tz::Tz = a.timezone.parse().unwrap_or(chrono_tz::Asia::Tokyo);
        if in_quiet_hours(now.with_timezone(&tz).time(), a.quiet_start, a.quiet_end) {
            continue; // BR-12: dời tới hết khung giờ im lặng; lần kéo tỷ giá kế tiếp sẽ đánh giá lại.
        }
        if a.mode == "RECURRING"
            && a.last_triggered_at
                .is_some_and(|t| now - t < Duration::hours(24))
        {
            continue;
        }
        let base = st.config.public_base_url.clone().unwrap_or_default();
        let body = format!(
            "Wischeck — cảnh báo tỷ giá\n{value_text}\nNgưỡng của bạn: {}\nXem so sánh: {base}/so-sanh?corridor={}\nTrả lời TẮT để tạm dừng mọi cảnh báo.",
            threshold_text(&a.kind, threshold),
            a.corridor_code
        );
        enqueue(
            st,
            a.user_id,
            &a.channels,
            "Wischeck: tỷ giá đã chạm ngưỡng",
            &body,
        )
        .await?;
        sqlx::query("insert into alert_events (alert_id, snapshot) values ($1, $2)")
            .bind(a.id)
            .bind(sqlx::types::Json(
                serde_json::json!({ "value": value, "mid": mid.rate, "text": value_text }),
            ))
            .execute(&st.pool)
            .await?;
        sqlx::query("update alerts set armed = false, last_triggered_at = $2, status = case when mode = 'ONCE' then 'COMPLETED' else status end where id = $1")
            .bind(a.id)
            .bind(now)
            .execute(&st.pool)
            .await?;
        fired += 1;
    }
    Ok(fired)
}

pub fn threshold_text(kind: &str, t: Decimal) -> String {
    match kind {
        "MID_RATE_ABOVE" => format!("tỷ giá ≥ {}", fmt::rate(t)),
        "MID_RATE_BELOW" => format!("tỷ giá ≤ {}", fmt::rate(t)),
        "RECEIVE_AMOUNT_ABOVE" => format!("thực nhận ≥ {}", fmt::vnd(t)),
        "CHANGE_PCT_24H" => format!("biến động ≥ {}% trong 24 giờ", fmt::decimal_vi(t, 2)),
        "TREND_VERY_GOOD" => "tỷ giá ở mức cao trong 30 ngày".into(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Nhắc gửi định kỳ (FR-RMD-002)
// ---------------------------------------------------------------------------

/// Ngày lĩnh lương thực tế trong tháng: lùi về ngày làm việc trước đó nếu rơi vào ngày nghỉ.
pub fn adjusted_payday(
    year: i32,
    month: u32,
    payday: u32,
    holidays: &std::collections::HashSet<NaiveDate>,
) -> Option<NaiveDate> {
    let last = NaiveDate::from_ymd_opt(
        if month == 12 { year + 1 } else { year },
        if month == 12 { 1 } else { month + 1 },
        1,
    )?
    .pred_opt()?;
    let mut d = NaiveDate::from_ymd_opt(year, month, payday.min(last.day()))?;
    while eta::is_non_business(d, holidays) {
        d = d.pred_opt()?;
    }
    Some(d)
}

#[derive(FromRow)]
struct ReminderRow {
    id: Uuid,
    user_id: Uuid,
    corridor_code: String,
    payday: i32,
    amount: Decimal,
    window_days: i32,
    send_hour_local: i32,
    channels: Vec<String>,
    last_completed_period: Option<String>,
    last_sent_on: Option<NaiveDate>,
    timezone: String,
}

pub async fn reminders_tick(st: &AppState, now: DateTime<Utc>) -> anyhow::Result<usize> {
    let rows = sqlx::query_as::<_, ReminderRow>(
        "select r.id, r.user_id, r.corridor_code, r.payday, r.amount, r.window_days, r.send_hour_local, r.channels,
                r.last_completed_period, r.last_sent_on, u.timezone
         from reminders r join users u on u.id = r.user_id where r.status = 'ACTIVE'",
    )
    .fetch_all(&st.pool)
    .await?;
    let mut sent = 0;
    for r in rows {
        let tz: chrono_tz::Tz = r.timezone.parse().unwrap_or(chrono_tz::Asia::Tokyo);
        let local = now.with_timezone(&tz);
        let today = local.date_naive();
        let period = format!("{:04}-{:02}", today.year(), today.month());
        if r.last_completed_period.as_deref() == Some(period.as_str())
            || r.last_sent_on == Some(today)
            || i64::from(local.hour()) < i64::from(r.send_hour_local)
        {
            continue;
        }
        let Some(c) = db::corridor(&st.pool, &r.corridor_code).await? else {
            continue;
        };
        let hol = db::holidays(&st.pool, &c.source_country).await?;
        let Some(pay) = adjusted_payday(
            today.year(),
            today.month(),
            u32::try_from(r.payday).unwrap_or(25),
            &hol,
        ) else {
            continue;
        };
        if today < pay || today > pay + Duration::days(i64::from(r.window_days)) {
            continue;
        }
        let (products, _) = db::load_products(&st.pool, &c, now).await?;
        let snaps: Vec<_> = products.into_iter().map(|p| p.snapshot).collect();
        let mid = db::latest_mid(&st.pool, &c.pair()).await?;
        let input = quote_engine::CompareInput {
            mode: quote_engine::Mode::Send,
            amount: r.amount,
            apply_promos: false,
        };
        let Some(best) = quote_engine::compare(&input, &snaps, mid.as_ref().map(|m| m.rate))
            .into_iter()
            .find(|q| q.eligible)
        else {
            continue;
        };
        let name = snaps
            .iter()
            .find(|p| p.product_id == best.product_id)
            .map(|p| p.provider_name.clone())
            .unwrap_or_default();
        // Ước lượng "hôm qua" bằng tỷ lệ tỷ giá thị trường hôm qua/hôm nay (SRS §3.9, xấp xỉ).
        let yesterday: Option<(Decimal,)> = sqlx::query_as("select rate from mid_rates where pair = $1 and captured_at <= $2 order by captured_at desc limit 1")
            .bind(c.pair())
            .bind(now - Duration::hours(24))
            .fetch_optional(&st.pool)
            .await?;
        let delta_line = match (mid.as_ref(), yesterday) {
            (Some(m), Some((y,))) if !m.rate.is_zero() => insights::delta_headline_vi(
                best.receive_amount,
                (best.receive_amount * y / m.rate).floor(),
            ),
            _ => String::new(),
        };
        let trend = crate::service::trend(st, &c.pair(), 30, now)
            .await
            .ok()
            .flatten()
            .map(|t| t.headline_vi)
            .unwrap_or_default();
        let base = st.config.public_base_url.clone().unwrap_or_default();
        let body = format!(
            "Wischeck — nhắc gửi tiền tháng {}\nGửi {} hôm nay: nhiều nhất {} qua {name}.\n{delta_line}\n{trend}\nXem so sánh: {base}/so-sanh?amount={}\nĐã gửi rồi? Bấm \"Đã gửi tháng này\" trong trang Tài khoản để tắt nhắc tới tháng sau.",
            today.month(),
            fmt::foreign(r.amount, c.currency()),
            fmt::vnd(best.receive_amount),
            r.amount.normalize()
        );
        enqueue(st, r.user_id, &r.channels, "Wischeck: nhắc gửi tiền", &body).await?;
        sqlx::query("update reminders set last_sent_on = $2 where id = $1")
            .bind(r.id)
            .bind(today)
            .execute(&st.pool)
            .await?;
        sent += 1;
    }
    Ok(sent)
}

// ---------------------------------------------------------------------------
// Bot Telegram: liên kết tài khoản và lệnh trong chat (FR-NTF-002, FR-NTF-006)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct TgUpdate {
    pub update_id: i64,
    pub message: Option<TgMessage>,
}

#[derive(Deserialize)]
pub struct TgMessage {
    pub chat: TgChat,
    pub text: Option<String>,
}

#[derive(Deserialize)]
pub struct TgChat {
    pub id: i64,
}

pub async fn handle_telegram(st: &AppState, upd: TgUpdate) -> anyhow::Result<()> {
    let Some(msg) = upd.message else {
        return Ok(());
    };
    let chat = msg.chat.id.to_string();
    let text = msg.text.unwrap_or_default();
    let t = text.trim();
    let reply = if let Some(token) = t
        .strip_prefix("/start")
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let row: Option<(Uuid,)> = sqlx::query_as("delete from channel_link_tokens where token = $1 and kind = 'TELEGRAM' and expires_at > now() returning user_id")
            .bind(token)
            .fetch_optional(&st.pool)
            .await?;
        match row {
            Some((user_id,)) => {
                sqlx::query(
                    "insert into notification_channels (user_id, kind, address, status, verified_at) values ($1, 'TELEGRAM', $2, 'CONNECTED', now())
                     on conflict (user_id, kind) do update set address = excluded.address, status = 'CONNECTED', verified_at = now()",
                )
                .bind(user_id)
                .bind(&chat)
                .execute(&st.pool)
                .await?;
                "Đã kết nối Wischeck với Telegram. Bạn sẽ nhận cảnh báo tỷ giá và nhắc gửi tiền tại đây.\nLệnh: TỶ GIÁ — xem tỷ giá hiện tại; TẮT — tạm dừng mọi cảnh báo.".to_string()
            }
            None => "Mã liên kết đã hết hạn. Vui lòng bấm \"Kết nối Telegram\" lại trên trang Tài khoản.".to_string(),
        }
    } else {
        let upper = t.to_uppercase();
        let user: Option<(Uuid,)> = sqlx::query_as("select user_id from notification_channels where kind = 'TELEGRAM' and address = $1 and status = 'CONNECTED'").bind(&chat).fetch_optional(&st.pool).await?;
        match (user, upper.as_str()) {
            (Some((uid,)), "TẮT" | "TAT" | "STOP" | "/STOP") => {
                let r = sqlx::query(
                    "update alerts set status = 'PAUSED' where user_id = $1 and status = 'ACTIVE'",
                )
                .bind(uid)
                .execute(&st.pool)
                .await?;
                format!(
                    "Đã tạm dừng {} cảnh báo. Bật lại trong trang Tài khoản → Cảnh báo.",
                    r.rows_affected()
                )
            }
            (_, "TỶ GIÁ" | "TY GIA" | "/RATE") => {
                match db::latest_mid(&st.pool, "JPY-VND").await? {
                    Some(m) => format!(
                        "Tỷ giá thị trường: 1 JPY = {} đ ({}).",
                        fmt::rate(m.rate),
                        fmt::ago(m.captured_at, Utc::now())
                    ),
                    None => "Chưa có tỷ giá.".into(),
                }
            }
            (None, _) => {
                "Chào bạn! Để nhận cảnh báo, hãy đăng nhập Wischeck → Tài khoản → Kết nối Telegram."
                    .into()
            }
            (Some(_), _) => {
                "Lệnh: TỶ GIÁ — xem tỷ giá hiện tại; TẮT — tạm dừng mọi cảnh báo.".into()
            }
        }
    };
    telegram_send(st, &chat, &reply).await
}

/// Long polling (dùng khi máy chủ không có địa chỉ công khai).
pub async fn telegram_poll_loop(st: AppState) {
    let Some(token) = st.config.telegram_bot_token.clone() else {
        return;
    };
    let mut offset: i64 = 0;
    loop {
        let res = async {
            let v: serde_json::Value = st
                .http
                .get(format!("https://api.telegram.org/bot{token}/getUpdates"))
                .query(&[("timeout", "25"), ("offset", &offset.to_string())])
                .timeout(std::time::Duration::from_secs(35))
                .send()
                .await?
                .json()
                .await?;
            let updates: Vec<TgUpdate> =
                serde_json::from_value(v["result"].clone()).unwrap_or_default();
            for u in updates {
                offset = offset.max(u.update_id + 1);
                if let Err(e) = handle_telegram(&st, u).await {
                    tracing::warn!(error = %e, "xử lý tin Telegram lỗi");
                }
            }
            Ok::<_, anyhow::Error>(())
        }
        .await;
        if let Err(e) = res {
            tracing::warn!(error = %e, "getUpdates lỗi");
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        }
    }
}

// ---------------------------------------------------------------------------
// Kịch bản demo (FR-ING-007): đẩy tỷ giá vượt ngưỡng cảnh báo để trình diễn
// ---------------------------------------------------------------------------

pub async fn demo_cross_threshold(st: &AppState) -> anyhow::Result<(Decimal, usize)> {
    let current = db::latest_mid(&st.pool, "JPY-VND")
        .await?
        .map(|m| m.rate)
        .unwrap_or(Decimal::new(17200, 2));
    let (target,): (Option<Decimal>,) = sqlx::query_as("select max(threshold) from alerts where status = 'ACTIVE' and kind = 'MID_RATE_ABOVE' and pair = 'JPY-VND'").fetch_one(&st.pool).await?;
    let new_rate = match target {
        Some(t) if t > current => t + Decimal::new(5, 2),
        _ => (current * Decimal::new(1005, 3)).round_dp(4),
    };
    db::insert_mid(
        &st.pool,
        "JPY-VND",
        Utc::now(),
        new_rate,
        "SIMULATED (kịch bản demo)",
    )
    .await?;
    db::refresh_daily(&st.pool).await?;
    let fired = evaluate_alerts(st, Utc::now()).await?;
    dispatch(st).await?;
    Ok((new_rate, fired))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::collections::HashSet;

    #[test]
    fn hysteresis() {
        assert_eq!(
            condition("MID_RATE_ABOVE", dec!(172.00), dec!(172)),
            (true, false)
        );
        assert_eq!(
            condition("MID_RATE_ABOVE", dec!(171.90), dec!(172)),
            (false, false)
        ); // trong vùng đệm 0,1%
        assert_eq!(
            condition("MID_RATE_ABOVE", dec!(171.80), dec!(172)),
            (false, true)
        );
        assert_eq!(
            condition("MID_RATE_BELOW", dec!(160), dec!(161)),
            (true, false)
        );
    }

    #[test]
    fn quiet_hours_overnight() {
        let t = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
        assert!(in_quiet_hours(t(23), Some(t(23)), Some(t(7))));
        assert!(in_quiet_hours(t(2), Some(t(23)), Some(t(7))));
        assert!(!in_quiet_hours(t(12), Some(t(23)), Some(t(7))));
        assert!(!in_quiet_hours(t(12), None, None));
    }

    #[test]
    fn payday_moves_back_from_weekend() {
        // 25/12/2027 là thứ Bảy → lùi về thứ Sáu 24/12.
        assert_eq!(
            adjusted_payday(2027, 12, 25, &HashSet::new()),
            NaiveDate::from_ymd_opt(2027, 12, 24)
        );
        // Ngày 31 ở tháng 2 → ngày cuối tháng (28/02/2027 là Chủ nhật → 26/02 thứ Sáu).
        assert_eq!(
            adjusted_payday(2027, 2, 31, &HashSet::new()),
            NaiveDate::from_ymd_opt(2027, 2, 26)
        );
    }
}
