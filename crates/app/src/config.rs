//! Cấu hình đọc từ biến môi trường (xem `.env.example`).

use anyhow::Context;

#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub pass: String,
    pub from: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    /// Ví dụ: `postgres://wischeck@localhost:5544/wischeck?host=/home/research01/wischeck-pg`
    pub database_url: String,
    pub bind_addr: String,
    pub static_dir: String,
    /// Thư mục font dùng để vẽ phiếu PNG (Be Vietnam Pro).
    pub font_dir: String,
    /// URL công khai của web app, ví dụ `https://wischeck.example.com` (dùng cho OAuth, link trong tin nhắn).
    pub public_base_url: Option<String>,
    /// Đặt cờ `Secure` cho cookie phiên (bật khi chạy HTTPS).
    pub cookie_secure: bool,
    /// `ACCOUNTS_ENABLED=true` mở tài khoản thành viên (cảnh báo, nhắc gửi, link người nhận).
    /// Mặc định tắt: web không có đăng nhập, chỉ quản trị viên vào được qua `/admin`.
    pub accounts_enabled: bool,
    /// `DEMO_MODE=true` bật nguồn dữ liệu mô phỏng và kịch bản demo (FR-ING-007).
    pub demo_mode: bool,
    /// Có chạy job kéo tỷ giá thị trường hay không.
    pub fx_poll_enabled: bool,
    /// Ngưỡng độ tươi (BR-05, BR-06), đơn vị giờ.
    pub mid_stale_hours: i64,
    pub manual_stale_hours: i64,
    pub api_stale_hours: i64,
    pub exclude_after_hours: i64,
    pub google_client_id: Option<String>,
    pub google_client_secret: Option<String>,
    pub smtp: Option<SmtpConfig>,
    /// Token bot Telegram (BotFather) và tên bot (không có @).
    pub telegram_bot_token: Option<String>,
    pub telegram_bot_username: Option<String>,
    /// Đọc IP client từ `CF-Connecting-IP`/`X-Forwarded-For` (chỉ bật khi đứng sau proxy tin cậy).
    pub trust_proxy: bool,
    /// Giới hạn request/phút/IP cho so sánh, công cụ, thao tác ghi (NFR-13). 0 = tắt.
    pub rate_limit_heavy: u32,
    /// Giới hạn request/phút/IP cho các GET còn lại. 0 = tắt.
    pub rate_limit_get: u32,
    /// Thư mục cache ảnh phiếu PNG (FR-CARD-003).
    pub card_cache_dir: String,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn env_opt(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn env_i64(key: &str, default: i64) -> anyhow::Result<i64> {
    env_or(key, &default.to_string())
        .parse()
        .with_context(|| format!("{key} phải là số nguyên"))
}

fn env_u32(key: &str, default: u32) -> anyhow::Result<u32> {
    env_or(key, &default.to_string())
        .parse()
        .with_context(|| format!("{key} phải là số nguyên không âm"))
}

impl Config {
    /// Cấu hình cho test: không gọi mạng, ngưỡng mặc định.
    #[cfg(test)]
    pub fn for_test() -> Self {
        Config {
            database_url: String::new(),
            bind_addr: "127.0.0.1:0".into(),
            static_dir: "static".into(),
            font_dir: "../../assets/fonts".into(),
            public_base_url: Some("http://localhost".into()),
            cookie_secure: false,
            accounts_enabled: true,
            demo_mode: true,
            fx_poll_enabled: false,
            mid_stale_hours: 36,
            manual_stale_hours: 72,
            api_stale_hours: 6,
            exclude_after_hours: 24 * 7,
            google_client_id: None,
            google_client_secret: None,
            smtp: None,
            telegram_bot_token: None,
            telegram_bot_username: None,
            trust_proxy: false,
            rate_limit_heavy: 0,
            rate_limit_get: 0,
            card_cache_dir: std::env::temp_dir()
                .join(format!("wischeck-cards-test-{}", std::process::id()))
                .to_string_lossy()
                .into_owned(),
        }
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let smtp = match env_opt("SMTP_HOST") {
            Some(host) => Some(SmtpConfig {
                host,
                port: env_or("SMTP_PORT", "587")
                    .parse()
                    .context("SMTP_PORT phải là số")?,
                user: env_or("SMTP_USER", ""),
                pass: env_or("SMTP_PASS", ""),
                from: env_opt("SMTP_FROM").context("thiếu SMTP_FROM")?,
            }),
            None => None,
        };
        Ok(Config {
            database_url: std::env::var("DATABASE_URL")
                .context("thiếu biến môi trường DATABASE_URL")?,
            bind_addr: env_or("BIND_ADDR", "127.0.0.1:8080"),
            static_dir: env_or("STATIC_DIR", "static"),
            font_dir: env_or("FONT_DIR", "assets/fonts"),
            public_base_url: env_opt("PUBLIC_BASE_URL")
                .map(|u| u.trim_end_matches('/').to_string()),
            cookie_secure: env_or("COOKIE_SECURE", "false") == "true",
            accounts_enabled: env_or("ACCOUNTS_ENABLED", "false") == "true",
            demo_mode: env_or("DEMO_MODE", "false") == "true",
            fx_poll_enabled: env_or("FX_POLL", "true") == "true",
            mid_stale_hours: env_i64("MID_STALE_HOURS", 36)?,
            manual_stale_hours: env_i64("MANUAL_STALE_HOURS", 72)?,
            api_stale_hours: env_i64("API_STALE_HOURS", 6)?,
            exclude_after_hours: env_i64("EXCLUDE_AFTER_HOURS", 24 * 7)?,
            google_client_id: env_opt("GOOGLE_CLIENT_ID"),
            google_client_secret: env_opt("GOOGLE_CLIENT_SECRET"),
            smtp,
            telegram_bot_token: env_opt("TELEGRAM_BOT_TOKEN"),
            telegram_bot_username: env_opt("TELEGRAM_BOT_USERNAME"),
            trust_proxy: env_or("TRUST_PROXY", "false") == "true",
            rate_limit_heavy: env_u32("RATE_LIMIT_HEAVY", 60)?,
            rate_limit_get: env_u32("RATE_LIMIT_GET", 600)?,
            card_cache_dir: env_or("CARD_CACHE_DIR", "data/cards"),
        })
    }
}
