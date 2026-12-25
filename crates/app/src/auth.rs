//! Đăng nhập, phiên phía server và CSRF (FR-AUTH-001…003, 04-API §2).
//!
//! - Phiên: cookie `wc_session` chứa token ngẫu nhiên; CSDL chỉ lưu SHA-256 của token.
//! - CSRF: double-submit cookie `wc_csrf` + trường `csrf` trong form / header `X-CSRF-Token`.
//! - Đăng nhập: mã OTP qua email hoặc Google OAuth (PKCE).

use crate::error::AppError;
use crate::mailer;
use crate::state::AppState;
use crate::views::{message, render, Nav};
use askama::Template;
use axum::extract::{FromRequestParts, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Form, Router};
use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use base64::Engine;
use chrono::{Duration, Utc};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use sqlx::FromRow;
use uuid::Uuid;

pub const SESSION_COOKIE: &str = "wc_session";
pub const CSRF_COOKIE: &str = "wc_csrf";
const SESSION_DAYS: i64 = 30;
/// Câu trả lời chung khi chỉ quản trị viên được đăng nhập: không tiết lộ email nào có quyền.
const ADMIN_OTP_INFO: &str = "Nếu email này có quyền quản trị, mã 6 số đã được gửi (hoặc ghi trong log máy chủ khi chưa cấu hình email).";

pub fn random_token() -> String {
    format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple())
}

pub fn sha256_hex(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn b64url(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

#[derive(Debug, Clone, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub role: String,
    pub timezone: String,
}

impl User {
    pub fn is_staff(&self) -> bool {
        self.role == "ADMIN" || self.role == "DATA_OPS"
    }
    pub fn is_admin(&self) -> bool {
        self.role == "ADMIN"
    }
    pub fn label(&self) -> &str {
        if self.display_name.is_empty() {
            &self.email
        } else {
            &self.display_name
        }
    }
}

/// Token CSRF của request hiện tại (do middleware gắn vào).
#[derive(Debug, Clone)]
struct CsrfToken(String);

/// Người đang xem trang: có thể chưa đăng nhập.
#[derive(Debug, Clone)]
pub struct Viewer {
    pub user: Option<User>,
    pub csrf: String,
}

impl Viewer {
    pub fn nav(&self, st: &AppState, current: &'static str) -> Nav {
        Nav {
            user_label: self.user.as_ref().map(|u| u.label().to_string()),
            is_staff: self.user.as_ref().is_some_and(User::is_staff),
            accounts: st.config.accounts_enabled,
            csrf: self.csrf.clone(),
            current,
            demo: st.config.demo_mode,
        }
    }

    /// Kiểm tra token CSRF gửi kèm form.
    pub fn check_csrf(&self, token: &str) -> Result<(), AppError> {
        if !token.is_empty() && token == self.csrf {
            Ok(())
        } else {
            Err(AppError::field(
                "csrf",
                "INVALID",
                "Phiên làm việc đã hết hạn, vui lòng tải lại trang và thử lại.",
            ))
        }
    }

    /// Bắt buộc đăng nhập; nếu chưa thì chuyển tới trang đăng nhập.
    pub fn require(&self, next: &str) -> Result<&User, Response> {
        self.user.as_ref().ok_or_else(|| {
            Redirect::to(&format!("/dang-nhap?next={}", urlencode(next))).into_response()
        })
    }

    /// Bắt buộc là nhân sự vận hành (DATA_OPS hoặc ADMIN).
    pub fn require_staff(&self, next: &str) -> Result<&User, Response> {
        let u = self.require(next)?;
        if u.is_staff() {
            Ok(u)
        } else {
            Err((
                StatusCode::FORBIDDEN,
                "Bạn không có quyền truy cập trang quản trị.",
            )
                .into_response())
        }
    }
}

pub fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Chỉ chấp nhận đường dẫn nội bộ để tránh open redirect.
pub fn safe_next(next: Option<&str>) -> String {
    match next {
        Some(n) if n.starts_with('/') && !n.starts_with("//") && !n.contains('\\') => n.to_string(),
        _ => "/".to_string(),
    }
}

impl FromRequestParts<AppState> for Viewer {
    type Rejection = std::convert::Infallible;

    async fn from_request_parts(parts: &mut Parts, st: &AppState) -> Result<Self, Self::Rejection> {
        let jar = CookieJar::from_headers(&parts.headers);
        let csrf = parts
            .extensions
            .get::<CsrfToken>()
            .map(|c| c.0.clone())
            .or_else(|| jar.get(CSRF_COOKIE).map(|c| c.value().to_string()))
            .unwrap_or_default();
        let user = match jar.get(SESSION_COOKIE) {
            Some(c) => sqlx::query_as::<_, User>(
                "select u.id, u.email, u.display_name, u.role, u.timezone from sessions s join users u on u.id = s.user_id
                 where s.token_hash = $1 and s.expires_at > now()",
            )
            .bind(sha256_hex(c.value()))
            .fetch_optional(&st.pool)
            .await
            .unwrap_or_else(|e| {
                tracing::warn!(error = %e, "không đọc được phiên");
                None
            }),
            None => None,
        };
        Ok(Viewer { user, csrf })
    }
}

/// Middleware: bảo đảm mỗi trình duyệt có cookie CSRF.
pub async fn csrf_cookie(mut req: Request, next: Next) -> Response {
    let jar = CookieJar::from_headers(req.headers());
    let existing = jar
        .get(CSRF_COOKIE)
        .map(|c| c.value().to_string())
        .filter(|v| v.len() >= 32);
    let token = existing.clone().unwrap_or_else(random_token);
    req.extensions_mut().insert(CsrfToken(token.clone()));
    let mut res = next.run(req).await;
    if existing.is_none() {
        let c = format!("{CSRF_COOKIE}={token}; Path=/; SameSite=Lax; HttpOnly; Max-Age=31536000");
        if let Ok(v) = HeaderValue::from_str(&c) {
            res.headers_mut().append(header::SET_COOKIE, v);
        }
    }
    res
}

fn session_cookie(token: String, secure: bool) -> Cookie<'static> {
    Cookie::build((SESSION_COOKIE, token))
        .path("/")
        .http_only(true)
        .secure(secure)
        .same_site(SameSite::Lax)
        .max_age(time_days(SESSION_DAYS))
        .build()
}

fn time_days(d: i64) -> time::Duration {
    time::Duration::days(d)
}

/// Id của người dùng nếu email này là nhân sự vận hành (DATA_OPS hoặc ADMIN).
async fn staff_id(st: &AppState, email: &str) -> Result<Option<Uuid>, AppError> {
    let row: Option<(Uuid,)> =
        sqlx::query_as("select id from users where email = $1 and role in ('ADMIN', 'DATA_OPS')")
            .bind(email)
            .fetch_optional(&st.pool)
            .await?;
    Ok(row.map(|(id,)| id))
}

/// Tạo (hoặc lấy) người dùng theo email rồi mở phiên mới. Khi không mở tài khoản thành viên thì
/// chỉ nhân sự vận hành đã được cấp quyền mới vào được.
async fn start_session(
    st: &AppState,
    email: &str,
    name: &str,
    jar: CookieJar,
) -> Result<CookieJar, AppError> {
    let email = email.trim().to_lowercase();
    if !st.config.accounts_enabled && staff_id(st, &email).await?.is_none() {
        return Err(AppError::field(
            "email",
            "FORBIDDEN",
            "Email này không có quyền vào trang quản trị.",
        ));
    }
    let (user_id,): (Uuid,) = sqlx::query_as(
        "insert into users (email, display_name) values ($1, $2)
         on conflict (email) do update set display_name = case when users.display_name = '' then excluded.display_name else users.display_name end
         returning id",
    )
    .bind(&email)
    .bind(name)
    .fetch_one(&st.pool)
    .await?;
    let token = random_token();
    sqlx::query("insert into sessions (token_hash, user_id, expires_at) values ($1, $2, $3)")
        .bind(sha256_hex(&token))
        .bind(user_id)
        .bind(Utc::now() + Duration::days(SESSION_DAYS))
        .execute(&st.pool)
        .await?;
    Ok(jar.add(session_cookie(token, st.config.cookie_secure)))
}

// ---------------------------------------------------------------------------
// Trang đăng nhập
// ---------------------------------------------------------------------------

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/dang-nhap", get(login_page))
        .route("/dang-nhap/otp", post(request_otp))
        .route("/dang-nhap/xac-minh", post(verify_otp))
        .route("/dang-nhap/google", get(google_start))
        .route("/dang-nhap/google/callback", get(google_callback))
        .route("/dang-xuat", post(logout))
}

#[derive(Template)]
#[template(path = "login.html")]
struct LoginPage {
    nav: Nav,
    next: String,
    step_code: bool,
    email: String,
    error: Option<String>,
    info: Option<String>,
    google_enabled: bool,
}

#[derive(Deserialize)]
struct NextQuery {
    next: Option<String>,
}

async fn login_page(State(st): State<AppState>, v: Viewer, Query(q): Query<NextQuery>) -> Response {
    if v.user.is_some() {
        return Redirect::to(&safe_next(q.next.as_deref())).into_response();
    }
    let next = safe_next(q.next.as_deref());
    if !st.config.accounts_enabled && !next.starts_with("/admin") {
        return message(
            v.nav(&st, "login"),
            StatusCode::NOT_FOUND,
            "Không tìm thấy trang",
            "Trang bạn tìm không tồn tại hoặc đã được chuyển đi.",
            "/",
        );
    }
    render(&LoginPage {
        nav: v.nav(&st, "login"),
        next,
        step_code: false,
        email: String::new(),
        error: None,
        info: None,
        google_enabled: st.config.google_client_id.is_some(),
    })
}

#[derive(Deserialize)]
struct OtpRequest {
    email: String,
    csrf: String,
    next: Option<String>,
}

fn valid_email(e: &str) -> bool {
    let e = e.trim();
    e.len() <= 254
        && e.split_once('@').is_some_and(|(a, d)| {
            !a.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.')
        })
        && !e.contains(char::is_whitespace)
}

async fn request_otp(State(st): State<AppState>, v: Viewer, Form(f): Form<OtpRequest>) -> Response {
    let next = safe_next(f.next.as_deref());
    let email = f.email.trim().to_lowercase();
    let page = |step_code: bool, error: Option<String>, info: Option<String>| LoginPage {
        nav: v.nav(&st, "login"),
        next: next.clone(),
        step_code,
        email: email.clone(),
        error,
        info,
        google_enabled: st.config.google_client_id.is_some(),
    };
    if let Err(e) = v.check_csrf(&f.csrf) {
        return render(&page(false, Some(e.user_message()), None));
    }
    if !valid_email(&email) {
        return render(&page(false, Some("Email không hợp lệ.".into()), None));
    }
    // Giới hạn 5 mã/giờ cho mỗi email (04-API §1.6).
    let recent: (i64,) = match sqlx::query_as("select count(*) from otp_codes where email = $1 and created_at > now() - interval '1 hour'").bind(&email).fetch_one(&st.pool).await {
        Ok(r) => r,
        Err(e) => return AppError::from(e).into_response(),
    };
    if recent.0 >= 5 {
        return render(&page(
            false,
            Some("Bạn đã yêu cầu quá nhiều mã. Vui lòng thử lại sau 1 giờ.".into()),
            None,
        ));
    }
    let admin_only = !st.config.accounts_enabled;
    if admin_only {
        match staff_id(&st, &email).await {
            Ok(Some(_)) => {}
            Ok(None) => return render(&page(true, None, Some(ADMIN_OTP_INFO.into()))),
            Err(e) => return e.into_response(),
        }
    }
    let n = Uuid::new_v4().as_u128() % 1_000_000;
    let code = format!("{n:06}");
    if let Err(e) = sqlx::query("insert into otp_codes (email, code_hash, expires_at) values ($1, $2, now() + interval '10 minutes')")
        .bind(&email)
        .bind(sha256_hex(&format!("{email}:{code}")))
        .execute(&st.pool)
        .await
    {
        return AppError::from(e).into_response();
    }
    let body = format!("Mã đăng nhập Wischeck của bạn là: {code}\n\nMã có hiệu lực trong 10 phút. Nếu bạn không yêu cầu, hãy bỏ qua email này.");
    let sent = mailer::send(&st, &email, "Mã đăng nhập Wischeck", &body).await;
    let info = match sent {
        Ok(true) => format!("Đã gửi mã 6 số tới {email}."),
        Ok(false) => {
            tracing::warn!(%email, %code, "SMTP chưa cấu hình — mã OTP (chỉ dùng khi phát triển)");
            "Máy chủ chưa cấu hình email: mã OTP đang được ghi trong log máy chủ (chế độ phát triển).".into()
        }
        Err(e) => {
            tracing::error!(error = %e, "gửi email OTP thất bại");
            return render(&page(
                false,
                Some("Không gửi được email. Vui lòng thử lại.".into()),
                None,
            ));
        }
    };
    let info = if admin_only {
        ADMIN_OTP_INFO.to_string()
    } else {
        info
    };
    render(&page(true, None, Some(info)))
}

#[derive(Deserialize)]
struct OtpVerify {
    email: String,
    code: String,
    csrf: String,
    next: Option<String>,
}

#[derive(FromRow)]
struct OtpRow {
    id: i64,
    code_hash: String,
    attempts: i32,
}

async fn verify_otp(
    State(st): State<AppState>,
    v: Viewer,
    jar: CookieJar,
    Form(f): Form<OtpVerify>,
) -> Response {
    let next = safe_next(f.next.as_deref());
    let email = f.email.trim().to_lowercase();
    let fail = |msg: &str| {
        render(&LoginPage {
            nav: v.nav(&st, "login"),
            next: next.clone(),
            step_code: true,
            email: email.clone(),
            error: Some(msg.to_string()),
            info: None,
            google_enabled: st.config.google_client_id.is_some(),
        })
    };
    if v.check_csrf(&f.csrf).is_err() {
        return fail("Phiên làm việc đã hết hạn, vui lòng tải lại trang.");
    }
    let row = sqlx::query_as::<_, OtpRow>(
        "select id, code_hash, attempts from otp_codes where email = $1 and used_at is null and expires_at > now() order by created_at desc limit 1",
    )
    .bind(&email)
    .fetch_optional(&st.pool)
    .await;
    let Ok(Some(row)) = row else {
        return fail("Mã đã hết hạn. Vui lòng yêu cầu mã mới.");
    };
    if row.attempts >= 5 {
        return fail("Bạn đã nhập sai quá 5 lần. Vui lòng yêu cầu mã mới.");
    }
    let code: String = f.code.chars().filter(char::is_ascii_digit).collect();
    if sha256_hex(&format!("{email}:{code}")) != row.code_hash {
        let _ = sqlx::query("update otp_codes set attempts = attempts + 1 where id = $1")
            .bind(row.id)
            .execute(&st.pool)
            .await;
        return fail("Mã không đúng.");
    }
    let _ = sqlx::query("update otp_codes set used_at = now() where id = $1")
        .bind(row.id)
        .execute(&st.pool)
        .await;
    match start_session(&st, &email, "", jar).await {
        Ok(jar) => (jar, Redirect::to(&next)).into_response(),
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct CsrfForm {
    csrf: String,
}

async fn logout(
    State(st): State<AppState>,
    v: Viewer,
    jar: CookieJar,
    Form(f): Form<CsrfForm>,
) -> Response {
    if v.check_csrf(&f.csrf).is_ok() {
        if let Some(c) = jar.get(SESSION_COOKIE) {
            let _ = sqlx::query("delete from sessions where token_hash = $1")
                .bind(sha256_hex(c.value()))
                .execute(&st.pool)
                .await;
        }
    }
    (
        jar.remove(Cookie::build(SESSION_COOKIE).path("/")),
        Redirect::to("/"),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// Google OAuth 2.0 + PKCE
// ---------------------------------------------------------------------------

async fn google_start(State(st): State<AppState>, Query(q): Query<NextQuery>) -> Response {
    let (Some(client_id), Some(base)) = (
        st.config.google_client_id.clone(),
        st.config.public_base_url.clone(),
    ) else {
        return (
            StatusCode::NOT_FOUND,
            "Đăng nhập Google chưa được cấu hình.",
        )
            .into_response();
    };
    let state = random_token();
    let verifier = random_token();
    let challenge = b64url(&Sha256::digest(verifier.as_bytes()));
    if let Err(e) = sqlx::query("insert into oauth_states (state, verifier, redirect, expires_at) values ($1, $2, $3, now() + interval '10 minutes')")
        .bind(&state)
        .bind(&verifier)
        .bind(safe_next(q.next.as_deref()))
        .execute(&st.pool)
        .await
    {
        return AppError::from(e).into_response();
    }
    let redirect_uri = format!("{base}/dang-nhap/google/callback");
    let url = format!(
        "https://accounts.google.com/o/oauth2/v2/auth?response_type=code&client_id={}&redirect_uri={}&scope=openid%20email%20profile&state={state}&code_challenge={challenge}&code_challenge_method=S256",
        urlencode(&client_id),
        urlencode(&redirect_uri)
    );
    Redirect::to(&url).into_response()
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
}

#[derive(Deserialize)]
struct TokenResponse {
    access_token: String,
}

#[derive(Deserialize)]
struct GoogleUser {
    email: String,
    #[serde(default)]
    email_verified: bool,
    #[serde(default)]
    name: String,
}

async fn google_callback(
    State(st): State<AppState>,
    jar: CookieJar,
    Query(q): Query<CallbackQuery>,
) -> Response {
    let res = async {
        let (Some(code), Some(state)) = (q.code, q.state) else {
            return Err(AppError::field("code", "MISSING", "Thiếu mã xác thực từ Google."));
        };
        let row: Option<(String, String)> = sqlx::query_as("delete from oauth_states where state = $1 and expires_at > now() returning verifier, redirect").bind(&state).fetch_optional(&st.pool).await?;
        let Some((verifier, redirect)) = row else {
            return Err(AppError::field("state", "INVALID", "Phiên đăng nhập Google đã hết hạn."));
        };
        let (client_id, secret, base) = (
            st.config.google_client_id.clone().unwrap_or_default(),
            st.config.google_client_secret.clone().unwrap_or_default(),
            st.config.public_base_url.clone().unwrap_or_default(),
        );
        let token: TokenResponse = st
            .http
            .post("https://oauth2.googleapis.com/token")
            .form(&[
                ("code", code.as_str()),
                ("client_id", client_id.as_str()),
                ("client_secret", secret.as_str()),
                ("redirect_uri", &format!("{base}/dang-nhap/google/callback")),
                ("grant_type", "authorization_code"),
                ("code_verifier", verifier.as_str()),
            ])
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| AppError::Internal(e.into()))?
            .json()
            .await
            .map_err(|e| AppError::Internal(e.into()))?;
        let user: GoogleUser = st
            .http
            .get("https://openidconnect.googleapis.com/v1/userinfo")
            .bearer_auth(&token.access_token)
            .send()
            .await
            .and_then(|r| r.error_for_status())
            .map_err(|e| AppError::Internal(e.into()))?
            .json()
            .await
            .map_err(|e| AppError::Internal(e.into()))?;
        if !user.email_verified {
            return Err(AppError::field("email", "UNVERIFIED", "Email Google chưa được xác minh."));
        }
        Ok((start_session(&st, &user.email, &user.name, jar).await?, redirect))
    }
    .await;
    match res {
        Ok((jar, redirect)) => (jar, Redirect::to(&redirect)).into_response(),
        Err(e) => (e.status(), e.user_message()).into_response(),
    }
}
