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

use crate::ingest::CORRIDOR;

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

/// Chuẩn bị dữ liệu nền: hành lang, tỷ giá thị trường thật + lịch sử, ngày lễ, nội dung.
/// Nhà cung cấp mẫu (Demo A–D) chỉ được tạo khi `DEMO_MODE=true`; khi tắt demo, dữ liệu nhà
/// cung cấp đến từ nguồn thật ở [`crate::ingest`]. Chạy lại an toàn. Trả `false` nếu không tạo gì mới.
pub async fn run(st: &AppState) -> anyhow::Result<bool> {
    seed_content(st).await?;
    let pool = &st.pool;
    let (corridors,): (i64,) = sqlx::query_as("select count(*) from corridors")
        .fetch_one(pool)
        .await?;
    crate::ingest::ensure_corridor(pool).await?;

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

    // Tỷ giá thị trường: bản mới nhất nếu có, nếu không (mất mạng) thì dùng 172,00 làm gốc minh họa.
    let mid = match db::latest_mid(pool, "JPY-VND").await? {
        Some(m) => m.rate,
        None => Decimal::new(17200, 2),
    };
    let now = Utc::now();
    let (demo_providers,): (i64,) =
        sqlx::query_as("select count(*) from providers where slug like 'demo-%'")
            .fetch_one(pool)
            .await?;
    let create_demo = st.config.demo_mode && demo_providers == 0;

    let mut tx = pool.begin().await?;
    if create_demo {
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

    // Chỉ ở chế độ demo và khi không tải được lịch sử thật: sinh 90 ngày dữ liệu mô phỏng.
    // Khi tắt demo không bao giờ sinh số liệu giả.
    let has_history: (i64,) =
        sqlx::query_as("select count(*) from mid_rates where pair = 'JPY-VND'")
            .fetch_one(pool)
            .await?;
    if st.config.demo_mode && has_history.0 < 20 {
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
    crate::ingest::apply_data_mode(st).await?;
    Ok(corridors == 0 || create_demo)
}

const GUIDE_RESIDENCE_CARD: &str = r#"Hướng dẫn tham khảo, cập nhật theo kinh nghiệm chung. Mỗi ứng dụng có thể yêu cầu khác nhau, hãy làm theo hướng dẫn trên ứng dụng.

## Cần chuẩn bị

- **Thẻ ngoại kiều (在留カード)** còn hạn. Nếu đã đổi địa chỉ, mặt sau thẻ phải có địa chỉ mới.
- **Mã số cá nhân My Number (マイナンバー)**: theo quy định của Nhật về chuyển tiền ra nước ngoài, nhà cung cấp thường yêu cầu khai báo My Number.
- Điện thoại có camera, nơi đủ sáng.

## Các bước chụp

1. Đặt thẻ trên nền tối, phẳng. Chụp **mặt trước** sao cho thấy đủ 4 góc thẻ.
2. Chụp **mặt sau**, kể cả khi mặt sau trống.
3. Nếu ứng dụng yêu cầu, nghiêng thẻ để camera thấy **độ dày** của thẻ.
4. Chụp **ảnh khuôn mặt (selfie)** theo khung trên màn hình. Không đeo khẩu trang, kính râm.

## Lỗi thường gặp khiến hồ sơ bị trả lại

- Ảnh bị **lóa đèn** che mất chữ hoặc ảnh chân dung trên thẻ.
- **Mất góc** thẻ hoặc ảnh bị mờ.
- **Tên khai báo không khớp** thứ tự họ tên in trên thẻ (ví dụ thẻ in `NGUYEN VAN A`).
- Địa chỉ khai báo khác địa chỉ trên thẻ.

## Mẹo

- Khai tên đúng y như trên thẻ, kể cả khoảng trắng.
- Hồ sơ thường được duyệt trong 1–2 ngày làm việc; nếu bị trả lại, đọc kỹ lý do trước khi chụp lại.
"#;

const GUIDE_INFORMAL: &str = r#"Hướng dẫn tham khảo về rủi ro khi chuyển tiền qua người trung gian không có giấy phép ("chuyển tay", "chuyển tay ba").

## Chuyển tiền "tay ba" là gì?

Bạn đưa tiền cho một cá nhân hoặc nhóm ở nước ngoài (thường quảng cáo trên mạng xã hội với tỷ giá cao), rồi người khác chuyển VND cho người nhà bạn từ một tài khoản ở Việt Nam.

## Rủi ro

- **Không có giấy phép**: ở Nhật, kinh doanh chuyển tiền phải đăng ký với cơ quan quản lý. Dùng kênh không phép có thể khiến bạn liên quan tới vi phạm pháp luật.
- **Mất tiền không đòi được**: không có cơ quan nào giải quyết khiếu nại.
- **Tài khoản người nhà ở Việt Nam có thể bị phong tỏa** nếu tiền chuyển vào có nguồn gốc bất hợp pháp.

## Dấu hiệu cần cảnh giác

- Tỷ giá **cao hơn hẳn** ngân hàng và các ứng dụng có giấy phép.
- Yêu cầu chuyển tiền vào **tài khoản cá nhân**.
- Hối thúc "chỉ hôm nay", "còn ít suất".

## Nên làm gì?

- Dùng trang **Kiểm tra kênh** của Wischeck để đối chiếu tên với danh sách tổ chức được cấp phép.
- So sánh chi phí thật trên trang **So sánh** — nhiều ứng dụng có giấy phép đã rất rẻ.
"#;

/// Nội dung mẫu: hướng dẫn eKYC (F09) và danh sách tổ chức được cấp phép (minh họa).
pub async fn seed_content(st: &AppState) -> anyhow::Result<()> {
    let (n,): (i64,) = sqlx::query_as("select count(*) from guides")
        .fetch_one(&st.pool)
        .await?;
    if n == 0 {
        for (slug, title, summary, country, body) in [
            ("chup-the-ngoai-kieu-ekyc", "Chụp thẻ ngoại kiều khi xác minh danh tính (eKYC)", "Chuẩn bị giấy tờ, các bước chụp và lỗi thường gặp khi mở tài khoản chuyển tiền ở Nhật.", "JP", GUIDE_RESIDENCE_CARD),
            ("chuyen-tien-tay-ba-rui-ro", "Chuyển tiền \"tay ba\": rủi ro và cách nhận biết", "Vì sao kênh không có giấy phép có thể khiến bạn mất tiền hoặc tài khoản người nhà bị phong tỏa.", "VN", GUIDE_INFORMAL),
        ] {
            sqlx::query("insert into guides (slug, title, summary, country, body_md) values ($1, $2, $3, $4, $5) on conflict (slug) do nothing")
                .bind(slug)
                .bind(title)
                .bind(summary)
                .bind(country)
                .bind(body)
                .execute(&st.pool)
                .await?;
        }
    }
    let (n,): (i64,) = sqlx::query_as("select count(*) from licensed_entities")
        .fetch_one(&st.pool)
        .await?;
    if n == 0 && st.config.demo_mode {
        let name = "Ví dụ Remittance Co., Ltd. (dữ liệu minh họa)";
        sqlx::query("insert into licensed_entities (name, name_normalized, country, regulator, license_no) values ($1, $2, 'JP', 'Kanto Local Finance Bureau (ví dụ minh họa)', 'Kanto-9999 (minh họa)')")
            .bind(name)
            .bind(crate::content::normalize_name(name))
            .execute(&st.pool)
            .await?;
    }
    Ok(())
}
