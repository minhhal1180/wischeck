//! Dữ liệu mẫu cho phát triển và demo (`wischeck seed`).
//!
//! Tên nhà cung cấp là **"Demo A–D"**, không dùng tên/logo thật (Kế hoạch §5). Tỷ giá của từng kênh
//! được đặt theo tỷ lệ chênh so với tỷ giá thị trường hiện có, để phí ẩn luôn hợp lý.

use crate::db;
use crate::state::AppState;
use anyhow::Context;
use chrono::{Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use domain::FeeTier;
use rust_decimal::Decimal;
use sqlx::types::Json;
use uuid::Uuid;

const CORRIDOR: &str = "JP-VN-JPY-VND";

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).expect("time")
}

fn schedule(
    cutoff: Option<NaiveTime>,
    weekend_payout: bool,
    p50: i64,
    p90: i64,
) -> serde_json::Value {
    let s = eta::ProductSchedule {
        source_tz: chrono_tz::Asia::Tokyo,
        cutoff_local: cutoff,
        processing_start_local: t(9, 0),
        operates_weekend_source: true,
        operates_weekend_payout: weekend_payout,
        payout_open_vn: t(8, 0),
        payout_close_vn: t(17, 0),
        processing_minutes_p50: p50,
        processing_minutes_p90: p90,
    };
    serde_json::to_value(s).expect("schedule json")
}

struct DemoProduct {
    provider: &'static str,
    pay_in: &'static str,
    payout: &'static str,
    fee_mode: &'static str,
    fee: i64,
    /// Chênh lệch tỷ giá so với thị trường, đơn vị 0,01% (ví dụ 150 = 1,50%).
    markup_bp: i64,
    limit_max: Option<i64>,
    schedule: serde_json::Value,
    cash_info: &'static str,
}

/// Tạo dữ liệu mẫu nếu CSDL còn trống. Trả `false` nếu đã có dữ liệu.
pub async fn run(st: &AppState) -> anyhow::Result<bool> {
    let existing: (i64,) = sqlx::query_as("select count(*) from providers")
        .fetch_one(&st.pool)
        .await?;
    if existing.0 > 0 {
        return Ok(false);
    }
    let pool = &st.pool;
    sqlx::query("insert into corridors (code, source_country, source_currency, target_currency, source_tz, default_amount) values ($1, 'JP', 'JPY', 'VND', 'Asia/Tokyo', 100000) on conflict do nothing")
        .bind(CORRIDOR)
        .execute(pool)
        .await?;

    // Ưu tiên dữ liệu thật: tỷ giá hiện tại + 90 ngày lịch sử từ nguồn miễn phí (khi FX_POLL bật).
    if st.config.fx_poll_enabled {
        match crate::jobs::poll_fx(st).await {
            Ok(n) => tracing::info!(inserted = n, "seed: đã lấy tỷ giá thị trường thật"),
            Err(e) => tracing::warn!(error = %e, "seed: không lấy được tỷ giá thật"),
        }
    }
    let history: (i64,) = sqlx::query_as("select count(*) from mid_rates where pair = 'JPY-VND'")
        .fetch_one(pool)
        .await?;
    if history.0 < 20 && st.config.fx_poll_enabled {
        match crate::jobs::backfill(st, 90).await {
            Ok(n) => tracing::info!(inserted = n, "seed: đã nạp lịch sử tỷ giá thật"),
            Err(e) => tracing::warn!(error = %e, "seed: không nạp được lịch sử"),
        }
    }

    let mut tx = pool.begin().await?;

    let providers = [
        (
            "demo-a",
            "Demo A",
            "Hỗ trợ tiếng Việt qua chat 9:00–18:00 JST (ví dụ minh họa)",
        ),
        (
            "demo-b",
            "Demo B",
            "Hotline tiếng Việt 24/7 (ví dụ minh họa)",
        ),
        (
            "demo-c",
            "Demo C",
            "Email tiếng Việt, phản hồi trong ngày (ví dụ minh họa)",
        ),
        (
            "demo-d",
            "Demo D",
            "Chưa hỗ trợ tiếng Việt (ví dụ minh họa)",
        ),
    ];
    let mut ids = std::collections::HashMap::new();
    for (i, (slug, name, vi)) in providers.iter().enumerate() {
        let id = Uuid::new_v4();
        ids.insert(*slug, id);
        sqlx::query("insert into providers (id, slug, name, legal_name, website_url, vi_support) values ($1, $2, $3, $4, $5, $6)")
            .bind(id)
            .bind(slug)
            .bind(name)
            .bind(format!("{name} Remittance K.K. (dữ liệu mẫu)"))
            .bind(format!("https://example.com/{slug}"))
            .bind(vi)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "insert into licenses (provider_id, country, regulator, license_type, license_no, status, verified_at, source_url)
             values ($1, 'JP', 'Kanto Local Finance Bureau (ví dụ minh họa)', 'Funds Transfer Service Provider', $2, 'VERIFIED', now(), 'https://www.fsa.go.jp/')",
        )
        .bind(id)
        .bind(format!("Kanto-0000{} (minh họa)", i + 1))
        .execute(&mut *tx)
        .await?;
    }

    let store_info = "Nộp tiền mặt tại Lawson, FamilyMart, 7-Eleven bằng mã thanh toán trên app; quầy mở 24/7. (ví dụ minh họa)";
    let products = [
        DemoProduct {
            provider: "demo-a",
            pay_in: "DEBIT_CARD",
            payout: "MOMO",
            fee_mode: "DEDUCTED",
            fee: 0,
            markup_bp: 150,
            limit_max: Some(1_000_000),
            schedule: schedule(None, true, 120, 300),
            cash_info: "",
        },
        DemoProduct {
            provider: "demo-b",
            pay_in: "BANK_TRANSFER",
            payout: "VN_BANK_ACCOUNT",
            fee_mode: "DEDUCTED",
            fee: 980,
            markup_bp: 41,
            limit_max: Some(1_000_000),
            schedule: schedule(None, true, 5, 15),
            cash_info: "",
        },
        DemoProduct {
            provider: "demo-b",
            pay_in: "CONVENIENCE_STORE",
            payout: "MOMO",
            fee_mode: "DEDUCTED",
            fee: 1200,
            markup_bp: 41,
            limit_max: Some(300_000),
            schedule: schedule(None, true, 10, 15),
            cash_info: store_info,
        },
        DemoProduct {
            provider: "demo-c",
            pay_in: "CONVENIENCE_STORE",
            payout: "CASH_PICKUP",
            fee_mode: "DEDUCTED",
            fee: 1500,
            markup_bp: 6,
            limit_max: Some(500_000),
            schedule: schedule(Some(t(15, 0)), false, 1440, 2880),
            cash_info: store_info,
        },
        DemoProduct {
            provider: "demo-d",
            pay_in: "BANK_TRANSFER",
            payout: "VN_BANK_ACCOUNT",
            fee_mode: "ON_TOP",
            fee: 500,
            markup_bp: 58,
            limit_max: Some(1_000_000),
            schedule: schedule(Some(t(15, 0)), false, 30, 120),
            cash_info: "",
        },
    ];

    // Tỷ giá thị trường: bản mới nhất nếu có, nếu không (mất mạng) thì dùng 172,00 làm gốc minh họa.
    let mid = match db::latest_mid(pool, "JPY-VND").await? {
        Some(m) => m.rate,
        None => Decimal::new(17200, 2),
    };
    let now = Utc::now();
    let mut promo_target = None;
    for p in &products {
        let pid = Uuid::new_v4();
        sqlx::query(
            "insert into products (id, provider_id, corridor_code, pay_in, payout, fee_mode, limit_min, limit_max, schedule, cash_payin_info)
             values ($1, $2, $3, $4, $5, $6, 1000, $7, $8, $9)",
        )
        .bind(pid)
        .bind(ids[p.provider])
        .bind(CORRIDOR)
        .bind(p.pay_in)
        .bind(p.payout)
        .bind(p.fee_mode)
        .bind(p.limit_max.map(Decimal::from))
        .bind(Json(&p.schedule))
        .bind(p.cash_info)
        .execute(&mut *tx)
        .await?;
        let tiers = vec![FeeTier::flat(Decimal::from(p.fee))];
        sqlx::query("insert into fee_schedules (product_id, version, valid_from, tiers) values ($1, 1, $2, $3)")
            .bind(pid)
            .bind(now - Duration::days(30))
            .bind(Json(&tiers))
            .execute(&mut *tx)
            .await?;
        let rate = (mid * (Decimal::ONE - Decimal::new(p.markup_bp, 4))).round_dp(2);
        sqlx::query("insert into provider_rates (product_id, captured_at, rate, source) values ($1, $2, $3, 'MANUAL')")
            .bind(pid)
            .bind(now)
            .bind(rate)
            .execute(&mut *tx)
            .await?;
        if p.provider == "demo-b" && p.pay_in == "BANK_TRANSFER" {
            promo_target = Some(pid);
        }
    }
    if let Some(pid) = promo_target {
        sqlx::query(
            "insert into promos (product_id, title, kind, value, new_customer_only, ends_at, terms)
             values ($1, 'Miễn phí lần chuyển đầu tiên', 'FEE_WAIVER', 0, true, $2, 'Áp dụng cho tài khoản mới (ví dụ minh họa)')",
        )
        .bind(pid)
        .bind(now + Duration::days(90))
        .execute(&mut *tx)
        .await?;
    }

    // Ngày nghỉ ngân hàng (tham khảo, cần rà soát hằng năm — FR-FLT-006).
    let holidays: &[(&str, (i32, u32, u32), &str)] = &[
        ("VN", (2027, 1, 1), "Tết Dương lịch"),
        ("VN", (2027, 4, 30), "Ngày Giải phóng miền Nam"),
        ("VN", (2027, 5, 1), "Quốc tế Lao động"),
        ("VN", (2027, 9, 2), "Quốc khánh"),
        ("JP", (2026, 12, 31), "Nghỉ cuối năm (ngân hàng)"),
        ("JP", (2027, 1, 1), "Năm mới"),
        ("JP", (2027, 1, 2), "Nghỉ đầu năm (ngân hàng)"),
        ("JP", (2027, 1, 3), "Nghỉ đầu năm (ngân hàng)"),
        ("JP", (2027, 1, 11), "Ngày Thành nhân"),
        ("JP", (2027, 2, 11), "Ngày Lập quốc"),
        ("JP", (2027, 2, 23), "Sinh nhật Thiên hoàng"),
        ("JP", (2027, 4, 29), "Ngày Showa"),
        ("JP", (2027, 5, 3), "Ngày Hiến pháp"),
        ("JP", (2027, 5, 4), "Ngày Xanh"),
        ("JP", (2027, 5, 5), "Ngày Thiếu nhi"),
    ];
    for (country, (y, m, d), name) in holidays {
        let date = NaiveDate::from_ymd_opt(*y, *m, *d).context("ngày lễ không hợp lệ")?;
        sqlx::query(
            "insert into holidays (country, date, name) values ($1, $2, $3) on conflict do nothing",
        )
        .bind(country)
        .bind(date)
        .bind(name)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;

    // Chỉ khi không tải được lịch sử thật: sinh 90 ngày dữ liệu mô phỏng kết thúc ở `mid`.
    let has_history: (i64,) =
        sqlx::query_as("select count(*) from mid_rates where pair = 'JPY-VND'")
            .fetch_one(pool)
            .await?;
    if has_history.0 < 20 {
        let today = now.date_naive();
        for back in (1..=90i64).rev() {
            let d = today - Duration::days(back);
            // Sóng tam giác có tính quyết định: ±1,2 đ quanh (mid − 0,8 đ) và tiến dần về mid.
            let phase = back % 24;
            let tri = if phase < 12 { phase } else { 24 - phase };
            let wave = Decimal::new(tri * 20 - 120, 2);
            let drift = Decimal::new(-back, 2);
            let rate = (mid - Decimal::new(80, 2) + wave + drift / Decimal::from(4)).round_dp(2);
            let ts = Utc.from_utc_datetime(&d.and_hms_opt(16, 0, 0).expect("time"));
            db::insert_mid(pool, "JPY-VND", ts, rate, "SIMULATED (dữ liệu mẫu)").await?;
        }
        db::insert_mid(pool, "JPY-VND", now, mid, "SIMULATED (dữ liệu mẫu)").await?;
        db::refresh_daily(pool).await?;
    }
    Ok(true)
}
