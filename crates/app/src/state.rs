use crate::cache::CompareCache;
use crate::config::Config;
use crate::ratelimit::RateLimiter;
use sqlx::PgPool;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<Config>,
    pub http: reqwest::Client,
    /// Bộ đếm giới hạn tần suất theo IP (NFR-13).
    pub limiter: Arc<RateLimiter>,
    /// Cache kết quả so sánh (FR-CAL-007).
    pub compare_cache: Arc<CompareCache>,
}
