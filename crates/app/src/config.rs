//! Cấu hình đọc từ biến môi trường.

use anyhow::Context;

#[derive(Debug, Clone)]
pub struct Config {
    /// Ví dụ: `postgres://wischeck@localhost:5544/wischeck?host=/home/research01/wischeck-pg`
    pub database_url: String,
    pub bind_addr: String,
    pub static_dir: String,
    /// `DEMO_MODE=true` bật nguồn dữ liệu mô phỏng (FR-ING-007).
    pub demo_mode: bool,
    /// Có chạy job kéo tỷ giá thị trường hay không.
    pub fx_poll_enabled: bool,
    /// Ngưỡng độ tươi (BR-05, BR-06), đơn vị giờ.
    pub mid_stale_hours: i64,
    pub manual_stale_hours: i64,
    pub api_stale_hours: i64,
    pub exclude_after_hours: i64,
}

fn env_or(key: &str, default: &str) -> String {
    std::env::var(key).unwrap_or_else(|_| default.to_string())
}

fn env_i64(key: &str, default: i64) -> anyhow::Result<i64> {
    env_or(key, &default.to_string())
        .parse()
        .with_context(|| format!("{key} phải là số nguyên"))
}

impl Config {
    /// Cấu hình cho test: không gọi mạng, ngưỡng mặc định.
    #[cfg(test)]
    pub fn for_test() -> Self {
        Config {
            database_url: String::new(),
            bind_addr: "127.0.0.1:0".into(),
            static_dir: "static".into(),
            demo_mode: false,
            fx_poll_enabled: false,
            mid_stale_hours: 36,
            manual_stale_hours: 72,
            api_stale_hours: 6,
            exclude_after_hours: 24 * 7,
        }
    }

    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Config {
            database_url: std::env::var("DATABASE_URL")
                .context("thiếu biến môi trường DATABASE_URL")?,
            bind_addr: env_or("BIND_ADDR", "127.0.0.1:8080"),
            static_dir: env_or("STATIC_DIR", "static"),
            demo_mode: env_or("DEMO_MODE", "false") == "true",
            fx_poll_enabled: env_or("FX_POLL", "true") == "true",
            mid_stale_hours: env_i64("MID_STALE_HOURS", 36)?,
            manual_stale_hours: env_i64("MANUAL_STALE_HOURS", 72)?,
            api_stale_hours: env_i64("API_STALE_HOURS", 6)?,
            exclude_after_hours: env_i64("EXCLUDE_AFTER_HOURS", 24 * 7)?,
        })
    }
}
