//! Giới hạn tần suất theo IP (NFR-13): cửa sổ cố định 1 phút, lưu trong bộ nhớ.
//!
//! - Nhóm "nặng" (so sánh, công cụ, phiếu PNG, mọi request ghi): `RATE_LIMIT_HEAVY`/phút/IP (mặc định 60).
//! - Các GET còn lại: `RATE_LIMIT_GET`/phút/IP (mặc định 600).
//! - `/static/*` và `/healthz` không bị giới hạn.
//!
//! IP lấy từ kết nối TCP. Khi chạy sau proxy tin cậy (Cloudflare Tunnel, nginx) và chỉ lắng nghe
//! trên 127.0.0.1, đặt `TRUST_PROXY=true` để đọc `CF-Connecting-IP` hoặc `X-Forwarded-For`.

use crate::state::AppState;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{Html, IntoResponse, Response};
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Class {
    Heavy,
    Get,
}

/// Bộ đếm theo `(ip, nhóm)` trong phút hiện tại.
pub struct RateLimiter {
    heavy: u32,
    get: u32,
    counters: Mutex<HashMap<(IpAddr, Class), (u64, u32)>>,
}

/// Kết quả kiểm tra: `Err(giây cần chờ)` khi vượt giới hạn.
pub type Verdict = Result<(), u64>;

impl RateLimiter {
    pub fn new(heavy: u32, get: u32) -> Self {
        RateLimiter {
            heavy,
            get,
            counters: Mutex::new(HashMap::new()),
        }
    }

    /// Ghi nhận một request lúc `now_secs` (giây Unix) và trả về có được phép hay không.
    pub fn check(&self, ip: IpAddr, class: Class, now_secs: u64) -> Verdict {
        let limit = match class {
            Class::Heavy => self.heavy,
            Class::Get => self.get,
        };
        if limit == 0 {
            return Ok(()); // 0 = tắt giới hạn
        }
        let window = now_secs / 60;
        let mut map = self
            .counters
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if map.len() > 50_000 {
            map.retain(|_, (w, _)| *w == window);
        }
        let entry = map.entry((ip, class)).or_insert((window, 0));
        if entry.0 != window {
            *entry = (window, 0);
        }
        if entry.1 >= limit {
            return Err(60 - now_secs % 60);
        }
        entry.1 += 1;
        Ok(())
    }
}

/// Phân loại request; `None` nghĩa là không giới hạn.
pub fn classify(method: &Method, path: &str) -> Option<Class> {
    if path.starts_with("/static/") || path == "/healthz" {
        return None;
    }
    if method != Method::GET && method != Method::HEAD {
        return Some(Class::Heavy);
    }
    let heavy = path == "/so-sanh"
        || path.starts_with("/cong-cu/")
        || path.ends_with("/card.png")
        || path.starts_with("/api/v1/quotes")
        || path.starts_with("/api/v1/tools");
    Some(if heavy { Class::Heavy } else { Class::Get })
}

/// IP của client: header proxy (nếu tin cậy) rồi tới địa chỉ kết nối TCP.
pub fn client_ip(headers: &HeaderMap, peer: Option<IpAddr>, trust_proxy: bool) -> IpAddr {
    if trust_proxy {
        let from_header = headers
            .get("cf-connecting-ip")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse().ok())
            .or_else(|| {
                headers
                    .get("x-forwarded-for")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.split(',').next())
                    .and_then(|v| v.trim().parse().ok())
            });
        if let Some(ip) = from_header {
            return ip;
        }
    }
    peer.unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub async fn middleware(State(st): State<AppState>, req: Request, next: Next) -> Response {
    let Some(class) = classify(req.method(), req.uri().path()) else {
        return next.run(req).await;
    };
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let ip = client_ip(req.headers(), peer, st.config.trust_proxy);
    match st.limiter.check(ip, class, now_secs()) {
        Ok(()) => next.run(req).await,
        Err(wait) => {
            tracing::info!(%ip, ?class, path = req.uri().path(), "rate limit");
            too_many(req.uri().path().starts_with("/api/"), wait)
        }
    }
}

fn too_many(api: bool, wait: u64) -> Response {
    let detail = format!("Bạn thao tác quá nhanh. Vui lòng thử lại sau {wait} giây.");
    let retry = wait.to_string();
    if api {
        let body = serde_json::json!({
            "type": "/errors/rate-limited",
            "title": "Quá nhiều yêu cầu",
            "status": 429,
            "code": "RATE_LIMITED",
            "detail": detail,
        });
        (
            StatusCode::TOO_MANY_REQUESTS,
            [
                (header::CONTENT_TYPE, "application/problem+json".to_string()),
                (header::RETRY_AFTER, retry),
            ],
            body.to_string(),
        )
            .into_response()
    } else {
        // Trang tối giản, không truy vấn CSDL (để không tốn tài nguyên khi bị dội request).
        let html = format!(
            "<!DOCTYPE html><html lang=\"vi\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>Quá nhiều yêu cầu · Wischeck</title><link rel=\"stylesheet\" href=\"/static/css/tokens.css\"><link rel=\"stylesheet\" href=\"/static/css/app.css\"></head><body><section class=\"sec\"><div class=\"wrap narrow\"><h1>Quá nhiều yêu cầu</h1><p style=\"margin-top:12px\">{detail}</p><p style=\"margin-top:20px\"><a class=\"wc-btn wc-btn--secondary\" href=\"/\">Về trang chủ</a></p></div></section></body></html>"
        );
        (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, retry)],
            Html(html),
        )
            .into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn fixed_window_blocks_then_resets() {
        let rl = RateLimiter::new(3, 10);
        let a = ip("203.0.113.7");
        let t = 6_000; // đầu một phút
        for _ in 0..3 {
            assert_eq!(rl.check(a, Class::Heavy, t), Ok(()));
        }
        assert_eq!(rl.check(a, Class::Heavy, t + 15), Err(45));
        // Nhóm GET và IP khác có bộ đếm riêng.
        assert_eq!(rl.check(a, Class::Get, t), Ok(()));
        assert_eq!(rl.check(ip("203.0.113.8"), Class::Heavy, t), Ok(()));
        // Phút mới thì đếm lại.
        assert_eq!(rl.check(a, Class::Heavy, t + 60), Ok(()));
    }

    #[test]
    fn zero_disables() {
        let rl = RateLimiter::new(0, 0);
        for _ in 0..1000 {
            assert_eq!(rl.check(ip("10.0.0.1"), Class::Heavy, 1), Ok(()));
        }
    }

    #[test]
    fn classification() {
        assert_eq!(classify(&Method::GET, "/static/css/app.css"), None);
        assert_eq!(classify(&Method::GET, "/healthz"), None);
        assert_eq!(classify(&Method::GET, "/so-sanh"), Some(Class::Heavy));
        assert_eq!(classify(&Method::GET, "/"), Some(Class::Get));
        assert_eq!(
            classify(&Method::GET, "/cong-cu/chia-luong"),
            Some(Class::Heavy)
        );
        assert_eq!(classify(&Method::GET, "/cong-cu"), Some(Class::Get));
        assert_eq!(
            classify(&Method::GET, "/c/abc/card.png"),
            Some(Class::Heavy)
        );
        assert_eq!(
            classify(&Method::POST, "/dang-nhap/otp"),
            Some(Class::Heavy)
        );
        assert_eq!(
            classify(&Method::POST, "/api/v1/quotes/compare"),
            Some(Class::Heavy)
        );
    }

    #[test]
    fn proxy_headers_only_when_trusted() {
        let mut h = HeaderMap::new();
        h.insert("cf-connecting-ip", "198.51.100.4".parse().unwrap());
        h.insert("x-forwarded-for", "192.0.2.1, 10.0.0.1".parse().unwrap());
        let peer = Some(ip("127.0.0.1"));
        assert_eq!(client_ip(&h, peer, false), ip("127.0.0.1"));
        assert_eq!(client_ip(&h, peer, true), ip("198.51.100.4"));
        h.remove("cf-connecting-ip");
        assert_eq!(client_ip(&h, peer, true), ip("192.0.2.1"));
        assert_eq!(client_ip(&HeaderMap::new(), None, true), ip("0.0.0.0"));
    }
}
