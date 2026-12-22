//! Cache kết quả so sánh trong bộ nhớ (FR-CAL-007).
//!
//! Khóa: `(data_version, phút hiện tại, CompareRequest)`, nên một kết quả sống tối đa 60 giây.
//! `data_version` tăng (và cache bị xóa) khi có dữ liệu mới: thao tác ghi trong `/admin`,
//! tỷ giá thị trường mới, làm mới tỷ giá demo, sản phẩm bị gắn cờ "đang xác minh".

use crate::dto::{CompareRequest, CompareResponse};
use crate::state::AppState;
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::Response;
use chrono::{DateTime, Utc};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

type Key = (u64, i64, CompareRequest);

const MAX_ENTRIES: usize = 2_000;

#[derive(Default)]
pub struct CompareCache {
    version: AtomicU64,
    map: Mutex<HashMap<Key, Arc<CompareResponse>>>,
}

fn bucket(now: DateTime<Utc>) -> i64 {
    now.timestamp().div_euclid(60)
}

impl CompareCache {
    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }

    /// Dữ liệu giá đã đổi: tăng phiên bản và xóa toàn bộ cache.
    pub fn bump(&self) {
        self.version.fetch_add(1, Ordering::AcqRel);
        self.lock().clear();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Arc<CompareResponse>>> {
        self.map.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn get(&self, req: &CompareRequest, now: DateTime<Utc>) -> Option<Arc<CompareResponse>> {
        self.lock()
            .get(&(self.version(), bucket(now), req.clone()))
            .cloned()
    }

    /// Lưu kết quả đã tính với phiên bản dữ liệu `version` đọc *trước* khi tính.
    pub fn put(
        &self,
        version: u64,
        req: &CompareRequest,
        now: DateTime<Utc>,
        resp: Arc<CompareResponse>,
    ) {
        if version != self.version() {
            return; // dữ liệu đổi trong lúc tính: không lưu kết quả cũ
        }
        let b = bucket(now);
        let mut map = self.lock();
        if map.len() >= MAX_ENTRIES {
            map.retain(|k, _| k.0 == version && k.1 == b);
            if map.len() >= MAX_ENTRIES {
                map.clear();
            }
        }
        map.insert((version, b, req.clone()), resp);
    }
}

/// Middleware cho router quản trị: mọi thao tác ghi thành công (2xx/3xx) đều làm mới cache.
pub async fn bump_on_admin_write(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let write = req.method() != Method::GET && req.method() != Method::HEAD;
    let res = next.run(req).await;
    if write && (res.status().is_success() || res.status().is_redirection()) {
        st.compare_cache.bump();
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dto::{Filters, ModeDto};
    use chrono::TimeZone;

    fn req(amount: &str) -> CompareRequest {
        CompareRequest {
            corridor: "JP-VN".into(),
            mode: ModeDto::Send,
            amount: amount.into(),
            filters: Filters::default(),
            apply_promos: true,
        }
    }

    fn resp() -> Arc<CompareResponse> {
        Arc::new(CompareResponse {
            comparison_id: String::new(),
            corridor: "JP-VN".into(),
            mode: ModeDto::Send,
            amount: rust_decimal::Decimal::ONE,
            source_currency: domain::Currency::JPY,
            target_currency: domain::Currency::VND,
            mid_rate: None,
            benchmark_receive: None,
            bank_reference: None,
            hidden_count: 0,
            results: vec![],
            disclaimer: String::new(),
        })
    }

    #[test]
    fn hit_within_minute_miss_after_bump_or_new_minute() {
        let c = CompareCache::default();
        let t = Utc.with_ymd_and_hms(2026, 12, 22, 3, 0, 5).unwrap();
        let v = c.version();
        c.put(v, &req("100000"), t, resp());
        assert!(c
            .get(&req("100000"), t + chrono::Duration::seconds(50))
            .is_some());
        assert!(c.get(&req("200000"), t).is_none());
        assert!(c
            .get(&req("100000"), t + chrono::Duration::seconds(60))
            .is_none());
        c.bump();
        assert!(c.get(&req("100000"), t).is_none());
        // Kết quả tính với phiên bản cũ không được lưu.
        c.put(v, &req("100000"), t, resp());
        assert!(c.get(&req("100000"), t).is_none());
    }
}
