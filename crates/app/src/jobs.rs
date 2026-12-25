//! Job nền chạy trong cùng tiến trình (SRS §10): kéo tỷ giá thị trường, chế độ demo.

use crate::db;
use crate::state::AppState;
use anyhow::{bail, Context};
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Timelike, Utc};
use rust_decimal::Decimal;
use std::str::FromStr;

pub fn spawn(st: AppState) {
    // Ẩn/hiện dữ liệu mẫu theo DEMO_MODE ngay khi khởi động.
    let s = st.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::ingest::apply_data_mode(&s).await {
            tracing::warn!(error = %e, "apply_data_mode lỗi");
        }
    });
    // Outbox thông báo (FR-NTF-004): mỗi 10 giây.
    let s = st.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(10));
        loop {
            tick.tick().await;
            if let Err(e) = crate::notify::dispatch(&s).await {
                tracing::warn!(error = %e, "notify.dispatch lỗi");
            }
        }
    });
    // Nhắc gửi định kỳ (FR-RMD-002): mỗi 15 phút (gửi tối đa 1 lần/ngày/nhắc nhở).
    if st.config.accounts_enabled {
        let s = st.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(900));
            loop {
                tick.tick().await;
                if let Err(e) = crate::notify::reminders_tick(&s, chrono::Utc::now()).await {
                    tracing::warn!(error = %e, "reminders.tick lỗi");
                }
            }
        });
    }
    // Bot Telegram: long polling khi không dùng webhook.
    if st.config.accounts_enabled
        && st.config.telegram_bot_token.is_some()
        && std::env::var("TELEGRAM_WEBHOOK_SECRET")
            .map(|s| s.trim().is_empty())
            .unwrap_or(true)
    {
        tokio::spawn(crate::notify::telegram_poll_loop(st.clone()));
    }
    if st.config.fx_poll_enabled {
        let s = st.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(3600));
            loop {
                tick.tick().await;
                if let Err(e) = crate::ingest::ensure_corridor(&s.pool).await {
                    tracing::warn!(error = %e, "ensure_corridor lỗi");
                }
                match poll_fx(&s).await {
                    Ok(n) => tracing::info!(inserted = n, "fx.poll xong"),
                    Err(e) => tracing::warn!(error = %e, "fx.poll lỗi"),
                }
                // Hành lang mới chưa có lịch sử: nạp 90 ngày (chỉ chạy khi thiếu).
                match backfill_missing(&s).await {
                    Ok(n) if n > 0 => tracing::info!(inserted = n, "fx.backfill hành lang mới"),
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "fx.backfill lỗi"),
                }
                // Nguồn thật miễn phí: Wise (API so sánh), tỷ giá Vietcombank.
                crate::ingest::run_all(&s).await;
                if !s.config.accounts_enabled {
                    continue;
                }
                // FR-ALR-003: đánh giá cảnh báo ngay sau khi có tỷ giá mới.
                match crate::notify::evaluate_alerts(&s, chrono::Utc::now()).await {
                    Ok(n) if n > 0 => tracing::info!(fired = n, "alerts.evaluate"),
                    Ok(_) => {}
                    Err(e) => tracing::warn!(error = %e, "alerts.evaluate lỗi"),
                }
            }
        });
    }
    // FR-CARD-003: xóa ảnh phiếu đã cache quá 30 ngày, mỗi ngày một lần.
    let dir = st.config.card_cache_dir.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(86_400));
        loop {
            tick.tick().await;
            let d = dir.clone();
            match tokio::task::spawn_blocking(move || crate::card::prune_cache(&d)).await {
                Ok(n) if n > 0 => tracing::info!(removed = n, "card.cache dọn dẹp"),
                _ => {}
            }
        }
    });
    if st.config.demo_mode {
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(std::time::Duration::from_secs(600));
            loop {
                tick.tick().await;
                if let Err(e) = demo_refresh_provider_rates(&st).await {
                    tracing::warn!(error = %e, "demo.refresh lỗi");
                }
            }
        });
    }
}

fn json_decimal(v: &serde_json::Value) -> anyhow::Result<Decimal> {
    // Đọc số JSON qua chuỗi để không dùng số thực trong mã của dự án (CON-02).
    let s = v.to_string();
    Decimal::from_str(s.trim_matches('"'))
        .or_else(|_| Decimal::from_scientific(s.trim_matches('"')))
        .with_context(|| format!("không đọc được số {s}"))
}

/// Nguồn chính: open.er-api.com (miễn phí, cập nhật hằng ngày). Dự phòng: fawazahmed0/currency-api.
async fn fetch_latest(
    st: &AppState,
    cur: &str,
) -> anyhow::Result<(Decimal, DateTime<Utc>, &'static str)> {
    let primary = async {
        let v: serde_json::Value = st
            .http
            .get(format!("https://open.er-api.com/v6/latest/{cur}"))
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        if v["result"] != "success" {
            bail!("open.er-api trả result={}", v["result"]);
        }
        let rate = json_decimal(&v["rates"]["VND"])?;
        let ts = v["time_last_update_unix"]
            .as_i64()
            .and_then(|s| Utc.timestamp_opt(s, 0).single())
            .unwrap_or_else(Utc::now);
        Ok::<_, anyhow::Error>((rate, ts, "open.er-api.com"))
    }
    .await;
    match primary {
        Ok(x) => Ok(x),
        Err(e) => {
            tracing::warn!(error = %e, "nguồn chính lỗi, chuyển sang nguồn dự phòng");
            let lc = cur.to_lowercase();
            let v: serde_json::Value = st
                .http
                .get(format!("https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@latest/v1/currencies/{lc}.json"))
                .send()
                .await?
                .error_for_status()?
                .json()
                .await?;
            let rate = json_decimal(&v[&lc]["vnd"])?;
            Ok((
                rate,
                Utc::now()
                    .with_minute(0)
                    .and_then(|t| t.with_second(0))
                    .unwrap_or_else(Utc::now),
                "currency-api",
            ))
        }
    }
}

/// FR-RATE-001: kéo tỷ giá thị trường cho mọi hành lang đang hoạt động.
pub async fn poll_fx(st: &AppState) -> anyhow::Result<usize> {
    let mut inserted = 0;
    for c in db::corridors(&st.pool).await? {
        // Lỗi một đồng tiền không chặn các đồng còn lại.
        match fetch_latest(st, &c.source_currency).await {
            Ok((rate, ts, source)) => {
                if db::insert_mid(&st.pool, &c.pair(), ts, rate, source).await? {
                    inserted += 1;
                }
            }
            Err(e) => tracing::warn!(pair = %c.pair(), error = %e, "fx.poll: bỏ qua cặp tiền"),
        }
    }
    db::refresh_daily(&st.pool).await?;
    if inserted > 0 {
        st.compare_cache.bump();
    }
    Ok(inserted)
}

/// FR-RATE-001b: nạp ngược lịch sử `days` ngày từ fawazahmed0/currency-api (có bản theo ngày).
pub async fn backfill(st: &AppState, days: i64) -> anyhow::Result<usize> {
    let all = db::corridors(&st.pool).await?;
    backfill_corridors(st, &all, days).await
}

/// Nạp lịch sử cho các hành lang còn ít hơn 20 điểm (ví dụ hành lang mới thêm). Trả số điểm thêm.
pub async fn backfill_missing(st: &AppState) -> anyhow::Result<usize> {
    let mut missing = Vec::new();
    for c in db::corridors(&st.pool).await? {
        let (n,): (i64,) = sqlx::query_as("select count(*) from mid_rates where pair = $1")
            .bind(c.pair())
            .fetch_one(&st.pool)
            .await?;
        if n < 20 {
            missing.push(c);
        }
    }
    if missing.is_empty() {
        return Ok(0);
    }
    backfill_corridors(st, &missing, 90).await
}

async fn backfill_corridors(
    st: &AppState,
    corridors: &[db::CorridorRow],
    days: i64,
) -> anyhow::Result<usize> {
    let mut inserted = 0;
    let today = Utc::now().date_naive();
    for c in corridors {
        let lc = c.source_currency.to_lowercase();
        for back in (1..=days).rev() {
            let d: NaiveDate = today - Duration::days(back);
            let url = format!(
                "https://cdn.jsdelivr.net/npm/@fawazahmed0/currency-api@{}/v1/currencies/{lc}.json",
                d.format("%Y-%m-%d")
            );
            let res = async {
                let v: serde_json::Value = st
                    .http
                    .get(&url)
                    .send()
                    .await?
                    .error_for_status()?
                    .json()
                    .await?;
                json_decimal(&v[&lc]["vnd"])
            }
            .await;
            match res {
                Ok(rate) => {
                    // Gán vào 23:00 giờ VN của ngày đó để làm giá đóng cửa.
                    let ts = Utc.from_utc_datetime(&d.and_hms_opt(16, 0, 0).expect("time"));
                    if db::insert_mid(&st.pool, &c.pair(), ts, rate, "currency-api (lịch sử)")
                        .await?
                    {
                        inserted += 1;
                    }
                }
                Err(e) => tracing::warn!(date = %d, error = %e, "backfill: bỏ qua ngày"),
            }
        }
    }
    db::refresh_daily(&st.pool).await?;
    Ok(inserted)
}

/// FR-ING-007 (rút gọn): ở chế độ demo, đóng dấu lại tỷ giá nhà cung cấp mỗi 10 phút để dữ liệu mẫu
/// không bị coi là cũ, với dao động nhỏ có tính quyết định (không dùng số ngẫu nhiên).
pub async fn demo_refresh_provider_rates(st: &AppState) -> anyhow::Result<u64> {
    let now = Utc::now();
    let step = i64::from(now.minute() / 10 % 5) - 2; // −2..2
    let jitter = Decimal::new(step, 2); // ±0,02 đ
    let r = sqlx::query(
        "insert into provider_rates (product_id, captured_at, min_amount, rate, source)
         select distinct on (product_id, min_amount) product_id, $1, min_amount, rate + $2, 'SIMULATED'
         from provider_rates where status = 'PUBLISHED'
         order by product_id, min_amount, captured_at desc",
    )
    .bind(now)
    .bind(jitter)
    .execute(&st.pool)
    .await?;
    st.compare_cache.bump();
    Ok(r.rows_affected())
}
