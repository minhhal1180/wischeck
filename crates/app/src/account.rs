//! Trang tài khoản (UC-10, UC-11), cảnh báo (UC-12), nhắc nhở (UC-14),
//! link theo dõi cho người nhận (UC-25, UC-26), xuất/xóa dữ liệu (FR-AUTH-005).

use crate::auth::{random_token, sha256_hex, User, Viewer};
use crate::db;
use crate::error::{AppError, AppResult};
use crate::fmt;
use crate::notify;
use crate::state::AppState;
use crate::views::{message, opts, render, Nav, Opt};
use crate::web::{pay_in_label, payout_label};
use askama::Template;
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::Router;
use axum_extra::extract::cookie::{Cookie, CookieJar};
use axum_extra::extract::Form;
use chrono::{DateTime, NaiveDateTime, NaiveTime, TimeZone, Utc};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::FromRow;
use uuid::Uuid;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/tai-khoan", get(overview).post(update_profile))
        .route("/tai-khoan/telegram", post(link_telegram))
        .route("/tai-khoan/telegram/ngat", post(unlink_telegram))
        .route("/tai-khoan/canh-bao", get(alerts).post(create_alert))
        .route("/tai-khoan/canh-bao/{id}", post(update_alert))
        .route("/tai-khoan/nhac-nho", get(reminders).post(create_reminder))
        .route("/tai-khoan/nhac-nho/{id}", post(update_reminder))
        .route("/tai-khoan/nguoi-nhan", get(links).post(create_link))
        .route("/tai-khoan/nguoi-nhan/{id}/thu-hoi", post(revoke_link))
        .route("/tai-khoan/xuat-du-lieu", get(export))
        .route("/tai-khoan/xoa", post(delete_account))
        .route("/r/{token}", get(recipient_view))
        .route("/r/{token}/da-nhan", post(recipient_received))
        .route("/api/v1/webhooks/telegram", post(telegram_webhook))
}

macro_rules! member {
    ($v:expr, $next:expr) => {
        match $v.require($next) {
            Ok(u) => u.clone(),
            Err(r) => return r,
        }
    };
}

fn done(r: AppResult<Response>) -> Response {
    r.unwrap_or_else(IntoResponse::into_response)
}

/// Hành lang người dùng chọn (mặc định JP→VN).
async fn corridor_of(st: &AppState, code: &str) -> AppResult<db::CorridorRow> {
    let code = if code.trim().is_empty() {
        crate::ingest::CORRIDOR
    } else {
        code.trim()
    };
    db::corridor(&st.pool, code)
        .await?
        .ok_or_else(|| AppError::field("corridor", "ENUM", "Hành lang không hợp lệ."))
}

fn nav(v: &Viewer, st: &AppState) -> Nav {
    v.nav(st, "account")
}

const TIMEZONES: &[(&str, &str)] = &[
    ("Asia/Tokyo", "Nhật Bản (JST)"),
    ("Asia/Seoul", "Hàn Quốc (KST)"),
    ("Asia/Shanghai", "Trung Quốc (CST)"),
    ("Asia/Taipei", "Đài Loan (CST)"),
    ("Asia/Ho_Chi_Minh", "Việt Nam (ICT)"),
    ("Europe/Berlin", "Trung Âu (CET)"),
    ("America/New_York", "Bờ Đông Mỹ (ET)"),
];

async fn telegram_connected(st: &AppState, user_id: Uuid) -> AppResult<bool> {
    let r: Option<(String,)> = sqlx::query_as(
        "select status from notification_channels where user_id = $1 and kind = 'TELEGRAM'",
    )
    .bind(user_id)
    .fetch_optional(&st.pool)
    .await?;
    Ok(r.is_some_and(|(s,)| s == "CONNECTED"))
}

// ---------------------------------------------------------------------------
// Tổng quan tài khoản
// ---------------------------------------------------------------------------

#[derive(Template)]
#[template(path = "account/overview.html")]
struct OverviewPage {
    nav: Nav,
    email: String,
    display_name: String,
    timezones: Vec<Opt>,
    telegram_connected: bool,
    telegram_enabled: bool,
    telegram_link: Option<String>,
    email_enabled: bool,
    counts: (i64, i64, i64),
    saved: bool,
}

async fn overview_page(
    st: &AppState,
    v: &Viewer,
    u: &User,
    telegram_link: Option<String>,
    saved: bool,
) -> AppResult<Response> {
    let (a, r, l): (i64, i64, i64) = sqlx::query_as(
        "select (select count(*) from alerts where user_id = $1 and status = 'ACTIVE'),
                (select count(*) from reminders where user_id = $1 and status = 'ACTIVE'),
                (select count(*) from recipient_links where user_id = $1 and revoked_at is null and expires_at > now())",
    )
    .bind(u.id)
    .fetch_one(&st.pool)
    .await?;
    Ok(render(&OverviewPage {
        nav: nav(v, st),
        email: u.email.clone(),
        display_name: u.display_name.clone(),
        timezones: opts(TIMEZONES, &u.timezone),
        telegram_connected: telegram_connected(st, u.id).await?,
        telegram_enabled: st.config.telegram_bot_token.is_some()
            && st.config.telegram_bot_username.is_some(),
        telegram_link,
        email_enabled: st.config.smtp.is_some(),
        counts: (a, r, l),
        saved,
    }))
}

async fn overview(State(st): State<AppState>, v: Viewer) -> Response {
    let u = member!(v, "/tai-khoan");
    done(overview_page(&st, &v, &u, None, false).await)
}

#[derive(Deserialize)]
struct ProfileForm {
    csrf: String,
    #[serde(default)]
    display_name: String,
    timezone: String,
}

async fn update_profile(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<ProfileForm>,
) -> Response {
    let u = member!(v, "/tai-khoan");
    done(
        async {
            v.check_csrf(&f.csrf)?;
            let tz = TIMEZONES
                .iter()
                .find(|(k, _)| *k == f.timezone)
                .map(|(k, _)| *k)
                .unwrap_or("Asia/Tokyo");
            sqlx::query("update users set display_name = $2, timezone = $3 where id = $1")
                .bind(u.id)
                .bind(f.display_name.trim().chars().take(50).collect::<String>())
                .bind(tz)
                .execute(&st.pool)
                .await?;
            let mut u2 = u.clone();
            u2.display_name = f.display_name.trim().to_string();
            u2.timezone = tz.to_string();
            overview_page(&st, &v, &u2, None, true).await
        }
        .await,
    )
}

#[derive(Deserialize)]
struct CsrfForm {
    csrf: String,
}

/// FR-NTF-002: tạo mã liên kết 15 phút và deeplink `t.me/<bot>?start=<mã>`.
async fn link_telegram(State(st): State<AppState>, v: Viewer, Form(f): Form<CsrfForm>) -> Response {
    let u = member!(v, "/tai-khoan");
    done(async {
        v.check_csrf(&f.csrf)?;
        let Some(bot) = st.config.telegram_bot_username.clone() else {
            return Err(AppError::DataUnavailable("Máy chủ chưa cấu hình bot Telegram.".into()));
        };
        let token = random_token()[..32].to_string();
        sqlx::query("insert into channel_link_tokens (token, user_id, kind, expires_at) values ($1, $2, 'TELEGRAM', now() + interval '15 minutes')")
            .bind(&token)
            .bind(u.id)
            .execute(&st.pool)
            .await?;
        overview_page(&st, &v, &u, Some(format!("https://t.me/{bot}?start={token}")), false).await
    }
    .await)
}

async fn unlink_telegram(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<CsrfForm>,
) -> Response {
    let u = member!(v, "/tai-khoan");
    done(
        async {
            v.check_csrf(&f.csrf)?;
            sqlx::query(
                "delete from notification_channels where user_id = $1 and kind = 'TELEGRAM'",
            )
            .bind(u.id)
            .execute(&st.pool)
            .await?;
            Ok(Redirect::to("/tai-khoan").into_response())
        }
        .await,
    )
}

// ---------------------------------------------------------------------------
// Cảnh báo tỷ giá
// ---------------------------------------------------------------------------

const ALERT_KINDS: &[(&str, &str)] = &[
    ("MID_RATE_ABOVE", "Tỷ giá thị trường ≥ ngưỡng"),
    ("MID_RATE_BELOW", "Tỷ giá thị trường ≤ ngưỡng"),
    (
        "RECEIVE_AMOUNT_ABOVE",
        "Số tiền người nhà nhận ≥ ngưỡng (VND)",
    ),
    ("CHANGE_PCT_24H", "Biến động trong 24 giờ ≥ ngưỡng (%)"),
    ("TREND_VERY_GOOD", "Tỷ giá ở mức cao trong 30 ngày"),
];

struct AlertView {
    id: Uuid,
    title: String,
    channels: String,
    status: String,
    active: bool,
    last: String,
    quiet: String,
}

#[derive(Template)]
#[template(path = "account/alerts.html")]
struct AlertsPage {
    nav: Nav,
    rows: Vec<AlertView>,
    kinds: Vec<Opt>,
    corridors: Vec<Opt>,
    mid_line: String,
    telegram_connected: bool,
    error: Option<String>,
    can_add: bool,
}

#[derive(FromRow)]
struct AlertDb {
    id: Uuid,
    kind: String,
    pair: String,
    threshold: Option<Decimal>,
    send_amount: Option<Decimal>,
    channels: Vec<String>,
    mode: String,
    quiet_start: Option<NaiveTime>,
    quiet_end: Option<NaiveTime>,
    status: String,
    last_triggered_at: Option<DateTime<Utc>>,
}

async fn alerts_page(
    st: &AppState,
    v: &Viewer,
    u: &User,
    error: Option<String>,
) -> AppResult<Response> {
    let now = Utc::now();
    let rows = sqlx::query_as::<_, AlertDb>(
        "select id, kind, pair, threshold, send_amount, channels, mode, quiet_start, quiet_end, status, last_triggered_at
         from alerts where user_id = $1 and status <> 'COMPLETED' or (user_id = $1 and last_triggered_at > now() - interval '30 days')
         order by created_at desc",
    )
    .bind(u.id)
    .fetch_all(&st.pool)
    .await?;
    let active_count = rows.iter().filter(|r| r.status == "ACTIVE").count();
    let rows = rows
        .into_iter()
        .map(|r| AlertView {
            id: r.id,
            title: {
                let base = r.pair.get(..3).unwrap_or("JPY");
                let mut s = notify::threshold_text(&r.kind, r.threshold.unwrap_or_default());
                if let Some(a) = r.send_amount {
                    let cur = domain::Currency::parse(base).unwrap_or(domain::Currency::JPY);
                    s = format!("Gửi {}: {s}", fmt::foreign(a, cur));
                }
                s = format!("{base} → VND · {s}");
                if r.mode == "ONCE" {
                    s.push_str(" · một lần");
                }
                s
            },
            channels: r
                .channels
                .iter()
                .map(|c| if c == "TELEGRAM" { "Telegram" } else { "Email" })
                .collect::<Vec<_>>()
                .join(", "),
            active: r.status == "ACTIVE",
            status: match r.status.as_str() {
                "ACTIVE" => "Đang bật".into(),
                "PAUSED" => "Tạm dừng".into(),
                _ => "Đã xong".into(),
            },
            last: r
                .last_triggered_at
                .map(|t| format!("Gửi lần cuối {}", fmt::ago(t, now)))
                .unwrap_or_else(|| "Chưa gửi lần nào".into()),
            quiet: match (r.quiet_start, r.quiet_end) {
                (Some(a), Some(b)) => {
                    format!("Im lặng {}–{}", a.format("%H:%M"), b.format("%H:%M"))
                }
                _ => String::new(),
            },
        })
        .collect();
    let mut parts = Vec::new();
    for c in db::corridors(&st.pool).await? {
        if let Some(m) = db::latest_mid(&st.pool, &c.pair()).await? {
            parts.push(format!(
                "1 {} = {} đ ({})",
                c.source_currency,
                fmt::rate(m.rate),
                fmt::ago(m.captured_at, now)
            ));
        }
    }
    let mid_line = if parts.is_empty() {
        String::new()
    } else {
        format!("Hiện tại: {}", parts.join(" · "))
    };
    Ok(render(&AlertsPage {
        nav: nav(v, st),
        rows,
        kinds: opts(ALERT_KINDS, "MID_RATE_ABOVE"),
        corridors: crate::admin::corridor_opts(st, crate::ingest::CORRIDOR).await?,
        mid_line,
        telegram_connected: telegram_connected(st, u.id).await?,
        error,
        can_add: active_count < 10,
    }))
}

async fn alerts(State(st): State<AppState>, v: Viewer) -> Response {
    let u = member!(v, "/tai-khoan/canh-bao");
    done(alerts_page(&st, &v, &u, None).await)
}

#[derive(Deserialize)]
struct AlertForm {
    csrf: String,
    #[serde(default)]
    corridor: String,
    kind: String,
    #[serde(default)]
    threshold: String,
    #[serde(default)]
    send_amount: String,
    #[serde(default)]
    channels: Vec<String>,
    #[serde(default)]
    once: Option<String>,
    #[serde(default)]
    quiet: Option<String>,
}

async fn create_alert(State(st): State<AppState>, v: Viewer, Form(f): Form<AlertForm>) -> Response {
    let u = member!(v, "/tai-khoan/canh-bao");
    let res = async {
        v.check_csrf(&f.csrf)?;
        if !ALERT_KINDS.iter().any(|(k, _)| *k == f.kind) {
            return Err(AppError::field("kind", "ENUM", "Loại cảnh báo không hợp lệ."));
        }
        let (n,): (i64,) = sqlx::query_as("select count(*) from alerts where user_id = $1 and status = 'ACTIVE'").bind(u.id).fetch_one(&st.pool).await?;
        if n >= 10 {
            return Err(AppError::field("alerts", "LIMIT_EXCEEDED", "Bạn đã có 10 cảnh báo đang bật (tối đa)."));
        }
        let threshold = if f.kind == "TREND_VERY_GOOD" {
            None
        } else {
            Some(crate::service::parse_vi_decimal(&f.threshold).ok_or_else(|| AppError::field("threshold", "FORMAT", "Ngưỡng không hợp lệ."))?)
        };
        if threshold.is_some_and(|t| t <= Decimal::ZERO) {
            return Err(AppError::field("threshold", "MIN", "Ngưỡng phải lớn hơn 0."));
        }
        let corridor = corridor_of(&st, &f.corridor).await?;
        let send_amount = if f.kind == "RECEIVE_AMOUNT_ABOVE" { Some(crate::service::parse_amount(&f.send_amount, corridor.currency())?) } else { None };
        let mut channels: Vec<String> = f.channels.iter().filter(|c| *c == "TELEGRAM" || *c == "EMAIL").cloned().collect();
        channels.dedup();
        if channels.is_empty() {
            return Err(AppError::field("channels", "REQUIRED", "Chọn ít nhất một kênh nhận thông báo."));
        }
        let (qs, qe) = if f.quiet.is_some() { (NaiveTime::from_hms_opt(23, 0, 0), NaiveTime::from_hms_opt(7, 0, 0)) } else { (None, None) };
        sqlx::query(
            "insert into alerts (user_id, kind, pair, corridor_code, threshold, send_amount, channels, mode, quiet_start, quiet_end)
             values ($1, $2, $9, $10, $3, $4, $5, $6, $7, $8)",
        )
        .bind(u.id)
        .bind(&f.kind)
        .bind(threshold)
        .bind(send_amount)
        .bind(&channels)
        .bind(if f.once.is_some() { "ONCE" } else { "RECURRING" })
        .bind(qs)
        .bind(qe)
        .bind(corridor.pair())
        .bind(&corridor.code)
        .execute(&st.pool)
        .await?;
        Ok::<_, AppError>(Redirect::to("/tai-khoan/canh-bao").into_response())
    }
    .await;
    match res {
        Ok(r) => r,
        Err(e @ AppError::Validation(_)) => {
            done(alerts_page(&st, &v, &u, Some(e.user_message())).await)
        }
        Err(e) => e.into_response(),
    }
}

#[derive(Deserialize)]
struct ActionForm {
    csrf: String,
    action: String,
}

async fn update_alert(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<ActionForm>,
) -> Response {
    let u = member!(v, "/tai-khoan/canh-bao");
    done(async {
        v.check_csrf(&f.csrf)?;
        let sql = match f.action.as_str() {
            "pause" => "update alerts set status = 'PAUSED' where id = $1 and user_id = $2",
            "resume" => "update alerts set status = 'ACTIVE', armed = true where id = $1 and user_id = $2",
            "delete" => "delete from alerts where id = $1 and user_id = $2",
            _ => return Err(AppError::field("action", "ENUM", "Thao tác không hợp lệ.")),
        };
        sqlx::query(sql).bind(id).bind(u.id).execute(&st.pool).await?;
        Ok(Redirect::to("/tai-khoan/canh-bao").into_response())
    }
    .await)
}

// ---------------------------------------------------------------------------
// Nhắc gửi định kỳ
// ---------------------------------------------------------------------------

struct ReminderView {
    id: Uuid,
    title: String,
    window: String,
    channels: String,
    active: bool,
    done_this_month: bool,
}

#[derive(Template)]
#[template(path = "account/reminders.html")]
struct RemindersPage {
    nav: Nav,
    rows: Vec<ReminderView>,
    corridors: Vec<Opt>,
    telegram_connected: bool,
    error: Option<String>,
}

#[derive(FromRow)]
struct ReminderDb {
    id: Uuid,
    payday: i32,
    amount: Decimal,
    window_days: i32,
    send_hour_local: i32,
    channels: Vec<String>,
    last_completed_period: Option<String>,
    status: String,
    source_currency: String,
}

fn current_period(u: &User) -> String {
    let tz: chrono_tz::Tz = u.timezone.parse().unwrap_or(chrono_tz::Asia::Tokyo);
    Utc::now().with_timezone(&tz).format("%Y-%m").to_string()
}

async fn reminders_page(
    st: &AppState,
    v: &Viewer,
    u: &User,
    error: Option<String>,
) -> AppResult<Response> {
    let period = current_period(u);
    let rows = sqlx::query_as::<_, ReminderDb>(
        "select r.id, r.payday, r.amount, r.window_days, r.send_hour_local, r.channels, r.last_completed_period, r.status, c.source_currency
         from reminders r join corridors c on c.code = r.corridor_code where r.user_id = $1 order by r.created_at",
    )
    .bind(u.id)
    .fetch_all(&st.pool)
    .await?
    .into_iter()
    .map(|r| ReminderView {
        id: r.id,
        title: format!(
            "Gửi {} sau ngày lương {}",
            fmt::foreign(r.amount, domain::Currency::parse(&r.source_currency).unwrap_or(domain::Currency::JPY)),
            r.payday
        ),
        window: format!("Nhắc lúc {}:00 trong {} ngày sau ngày lương (ngày lương rơi vào cuối tuần/ngày lễ thì lùi về ngày làm việc trước đó)", r.send_hour_local, r.window_days + 1),
        channels: r.channels.iter().map(|c| if c == "TELEGRAM" { "Telegram" } else { "Email" }).collect::<Vec<_>>().join(", "),
        active: r.status == "ACTIVE",
        done_this_month: r.last_completed_period.as_deref() == Some(period.as_str()),
    })
    .collect();
    Ok(render(&RemindersPage {
        nav: nav(v, st),
        rows,
        corridors: crate::admin::corridor_opts(st, crate::ingest::CORRIDOR).await?,
        telegram_connected: telegram_connected(st, u.id).await?,
        error,
    }))
}

async fn reminders(State(st): State<AppState>, v: Viewer) -> Response {
    let u = member!(v, "/tai-khoan/nhac-nho");
    done(reminders_page(&st, &v, &u, None).await)
}

#[derive(Deserialize)]
struct ReminderForm {
    csrf: String,
    #[serde(default)]
    corridor: String,
    payday: i32,
    amount: String,
    window_days: i32,
    send_hour: i32,
    #[serde(default)]
    channels: Vec<String>,
}

async fn create_reminder(
    State(st): State<AppState>,
    v: Viewer,
    Form(f): Form<ReminderForm>,
) -> Response {
    let u = member!(v, "/tai-khoan/nhac-nho");
    let res = async {
        v.check_csrf(&f.csrf)?;
        if !(1..=31).contains(&f.payday) || !(0..=7).contains(&f.window_days) || !(0..=23).contains(&f.send_hour) {
            return Err(AppError::field("payday", "RANGE", "Ngày lương 1–31, cửa sổ 0–7 ngày, giờ 0–23."));
        }
        let corridor = corridor_of(&st, &f.corridor).await?;
        let amount = crate::service::parse_amount(&f.amount, corridor.currency())?;
        let channels: Vec<String> = f.channels.iter().filter(|c| *c == "TELEGRAM" || *c == "EMAIL").cloned().collect();
        if channels.is_empty() {
            return Err(AppError::field("channels", "REQUIRED", "Chọn ít nhất một kênh nhận nhắc."));
        }
        sqlx::query("insert into reminders (user_id, corridor_code, payday, amount, window_days, send_hour_local, channels) values ($1, $7, $2, $3, $4, $5, $6)")
            .bind(u.id)
            .bind(f.payday)
            .bind(amount)
            .bind(f.window_days)
            .bind(f.send_hour)
            .bind(&channels)
            .bind(&corridor.code)
            .execute(&st.pool)
            .await?;
        Ok::<_, AppError>(Redirect::to("/tai-khoan/nhac-nho").into_response())
    }
    .await;
    match res {
        Ok(r) => r,
        Err(e @ AppError::Validation(_)) => {
            done(reminders_page(&st, &v, &u, Some(e.user_message())).await)
        }
        Err(e) => e.into_response(),
    }
}

async fn update_reminder(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<ActionForm>,
) -> Response {
    let u = member!(v, "/tai-khoan/nhac-nho");
    done(async {
        v.check_csrf(&f.csrf)?;
        let period = current_period(&u);
        let q = match f.action.as_str() {
            "done" => sqlx::query("update reminders set last_completed_period = $3 where id = $1 and user_id = $2").bind(id).bind(u.id).bind(period),
            "pause" => sqlx::query("update reminders set status = 'PAUSED' where id = $1 and user_id = $2").bind(id).bind(u.id),
            "resume" => sqlx::query("update reminders set status = 'ACTIVE' where id = $1 and user_id = $2").bind(id).bind(u.id),
            "delete" => sqlx::query("delete from reminders where id = $1 and user_id = $2").bind(id).bind(u.id),
            _ => return Err(AppError::field("action", "ENUM", "Thao tác không hợp lệ.")),
        };
        q.execute(&st.pool).await?;
        Ok(Redirect::to("/tai-khoan/nhac-nho").into_response())
    }
    .await)
}

// ---------------------------------------------------------------------------
// Link theo dõi cho người nhận (F14)
// ---------------------------------------------------------------------------

struct LinkView {
    id: Uuid,
    title: String,
    submitted: String,
    expires: String,
    status: String,
    live: bool,
}

#[derive(Template)]
#[template(path = "account/links.html")]
struct LinksPage {
    nav: Nav,
    rows: Vec<LinkView>,
    products: Vec<Opt>,
    created_url: Option<String>,
    now_local: String,
    error: Option<String>,
}

#[derive(FromRow)]
struct LinkDb {
    id: Uuid,
    provider: String,
    recipient_label: String,
    submitted_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    received_at: Option<DateTime<Utc>>,
    revoked_at: Option<DateTime<Utc>>,
}

async fn links_page(
    st: &AppState,
    v: &Viewer,
    u: &User,
    created_url: Option<String>,
    error: Option<String>,
) -> AppResult<Response> {
    let now = Utc::now();
    let tz: chrono_tz::Tz = u.timezone.parse().unwrap_or(chrono_tz::Asia::Tokyo);
    let rows = sqlx::query_as::<_, LinkDb>(
        "select l.id, pv.name as provider, l.recipient_label, l.submitted_at, l.expires_at, l.received_at, l.revoked_at
         from recipient_links l join products p on p.id = l.product_id join providers pv on pv.id = p.provider_id
         where l.user_id = $1 order by l.created_at desc limit 50",
    )
    .bind(u.id)
    .fetch_all(&st.pool)
    .await?
    .into_iter()
    .map(|l| {
        let live = l.revoked_at.is_none() && l.expires_at > now;
        LinkView {
            id: l.id,
            title: format!("{}{}", if l.recipient_label.is_empty() { String::new() } else { format!("{} · ", l.recipient_label) }, l.provider),
            submitted: format!("Gửi lúc {}", fmt::when(l.submitted_at, tz)),
            expires: format!("Hết hạn {}", fmt::when(l.expires_at, tz)),
            status: if l.received_at.is_some() {
                "Người nhà đã xác nhận nhận tiền".into()
            } else if l.revoked_at.is_some() {
                "Đã thu hồi".into()
            } else if !live {
                "Đã hết hạn".into()
            } else {
                "Đang hiệu lực".into()
            },
            live,
        }
    })
    .collect();
    let products = sqlx::query_as::<_, (Uuid, String, String, String)>(
        "select p.id, pv.name, p.pay_in, p.payout from products p join providers pv on pv.id = p.provider_id where p.status = 'ACTIVE' order by pv.name",
    )
    .fetch_all(&st.pool)
    .await?
    .into_iter()
    .map(|(id, name, pi, po)| Opt {
        value: id.to_string(),
        label: format!("{name} · {} → {}", db::parse_enum(&pi).map(pay_in_label).unwrap_or("?"), db::parse_enum(&po).map(payout_label).unwrap_or("?")),
        selected: false,
    })
    .collect();
    Ok(render(&LinksPage {
        nav: nav(v, st),
        rows,
        products,
        created_url,
        now_local: now.with_timezone(&tz).format("%Y-%m-%dT%H:%M").to_string(),
        error,
    }))
}

async fn links(State(st): State<AppState>, v: Viewer) -> Response {
    let u = member!(v, "/tai-khoan/nguoi-nhan");
    done(links_page(&st, &v, &u, None, None).await)
}

#[derive(Deserialize)]
struct LinkForm {
    csrf: String,
    product_id: Uuid,
    submitted_at: String,
    #[serde(default)]
    expected_vnd: String,
    show_amount: Option<String>,
    #[serde(default)]
    recipient_label: String,
    ttl_days: i64,
}

async fn create_link(State(st): State<AppState>, v: Viewer, Form(f): Form<LinkForm>) -> Response {
    let u = member!(v, "/tai-khoan/nguoi-nhan");
    let res = async {
        v.check_csrf(&f.csrf)?;
        if !(1..=30).contains(&f.ttl_days) {
            return Err(AppError::field("ttl_days", "RANGE", "Thời hạn link từ 1 đến 30 ngày (BR-16)."));
        }
        let tz: chrono_tz::Tz = u.timezone.parse().unwrap_or(chrono_tz::Asia::Tokyo);
        let naive = NaiveDateTime::parse_from_str(f.submitted_at.trim(), "%Y-%m-%dT%H:%M").map_err(|_| AppError::field("submitted_at", "FORMAT", "Thời điểm gửi không hợp lệ."))?;
        let submitted = tz.from_local_datetime(&naive).earliest().ok_or_else(|| AppError::field("submitted_at", "FORMAT", "Thời điểm gửi không hợp lệ."))?.with_timezone(&Utc);
        let expected = if f.expected_vnd.trim().is_empty() { None } else { Some(crate::service::parse_amount(&f.expected_vnd, domain::Currency::VND)?) };
        let token = random_token();
        sqlx::query(
            "insert into recipient_links (user_id, token_hash, product_id, submitted_at, expected_vnd, show_amount, recipient_label, expires_at)
             values ($1, $2, $3, $4, $5, $6, $7, now() + make_interval(days => $8))",
        )
        .bind(u.id)
        .bind(sha256_hex(&token))
        .bind(f.product_id)
        .bind(submitted)
        .bind(expected)
        .bind(f.show_amount.is_some() && expected.is_some())
        .bind(f.recipient_label.trim().chars().take(30).collect::<String>())
        .bind(i32::try_from(f.ttl_days).unwrap_or(7))
        .execute(&st.pool)
        .await?;
        let base = st.config.public_base_url.clone().unwrap_or_default();
        Ok::<_, AppError>(format!("{base}/r/{token}"))
    }
    .await;
    match res {
        Ok(url) => done(links_page(&st, &v, &u, Some(url), None).await),
        Err(e @ AppError::Validation(_)) => {
            done(links_page(&st, &v, &u, None, Some(e.user_message())).await)
        }
        Err(e) => e.into_response(),
    }
}

async fn revoke_link(
    State(st): State<AppState>,
    v: Viewer,
    Path(id): Path<Uuid>,
    Form(f): Form<CsrfForm>,
) -> Response {
    let u = member!(v, "/tai-khoan/nguoi-nhan");
    done(
        async {
            v.check_csrf(&f.csrf)?;
            sqlx::query(
                "update recipient_links set revoked_at = now() where id = $1 and user_id = $2",
            )
            .bind(id)
            .bind(u.id)
            .execute(&st.pool)
            .await?;
            Ok(Redirect::to("/tai-khoan/nguoi-nhan").into_response())
        }
        .await,
    )
}

#[derive(FromRow)]
struct PublicLink {
    id: Uuid,
    user_id: Uuid,
    provider: String,
    corridor_code: String,
    schedule: sqlx::types::Json<eta::ProductSchedule>,
    submitted_at: DateTime<Utc>,
    expected_vnd: Option<Decimal>,
    show_amount: bool,
    recipient_label: String,
    received_at: Option<DateTime<Utc>>,
}

async fn load_public_link(st: &AppState, token: &str) -> AppResult<Option<PublicLink>> {
    Ok(sqlx::query_as::<_, PublicLink>(
        "select l.id, l.user_id, pv.name as provider, p.corridor_code, p.schedule, l.submitted_at, l.expected_vnd, l.show_amount, l.recipient_label, l.received_at
         from recipient_links l join products p on p.id = l.product_id join providers pv on pv.id = p.provider_id
         where l.token_hash = $1 and l.revoked_at is null and l.expires_at > now()",
    )
    .bind(sha256_hex(token))
    .fetch_optional(&st.pool)
    .await?)
}

struct Step {
    label: String,
    when: String,
    done: bool,
}

#[derive(Template)]
#[template(path = "account/recipient.html")]
struct RecipientPage {
    nav: Nav,
    token: String,
    title: String,
    provider: String,
    amount: Option<String>,
    steps: Vec<Step>,
    explanation: String,
    received: Option<String>,
    thanked: bool,
}

async fn recipient_page(st: &AppState, v: &Viewer, token: &str, thanked: bool) -> Response {
    let mut nav = v.nav(st, "compare");
    nav.user_label = None;
    nav.is_staff = false;
    let res = async {
        let Some(l) = load_public_link(st, token).await? else {
            return Ok(None);
        };
        let c = db::corridor(&st.pool, &l.corridor_code).await?;
        let src_h = match &c {
            Some(c) => db::holidays(&st.pool, &c.source_country).await?,
            None => Default::default(),
        };
        let vn_h = db::holidays(&st.pool, "VN").await?;
        let e = eta::estimate(l.submitted_at, &l.schedule.0, &src_h, &vn_h);
        let now = Utc::now();
        let vn = eta::VN_TZ;
        Ok::<_, AppError>(Some(RecipientPage {
            nav: nav.clone(),
            token: token.to_string(),
            title: if l.recipient_label.is_empty() {
                "Tiền đang trên đường về".into()
            } else {
                format!("Gửi {}: tiền đang trên đường về", l.recipient_label)
            },
            provider: l.provider,
            amount: (l.show_amount)
                .then_some(l.expected_vnd)
                .flatten()
                .map(fmt::vnd),
            steps: vec![
                Step {
                    label: "Đã gửi".into(),
                    when: fmt::when(l.submitted_at, vn),
                    done: true,
                },
                Step {
                    label: "Đang xử lý".into(),
                    when: String::new(),
                    done: now >= l.submitted_at,
                },
                Step {
                    label: "Dự kiến về".into(),
                    when: format!(
                        "{} – {} (giờ VN)",
                        fmt::when(e.earliest, vn),
                        fmt::when(e.latest, vn)
                    ),
                    done: l.received_at.is_some() || now >= e.latest,
                },
            ],
            explanation: e.explanation.message_vi().to_string(),
            received: l.received_at.map(|t| fmt::when(t, vn)),
            thanked,
        }))
    }
    .await;
    match res {
        Ok(Some(p)) => {
            let mut r = render(&p);
            r.headers_mut()
                .insert("X-Robots-Tag", "noindex".parse().expect("header"));
            r.headers_mut()
                .insert("Referrer-Policy", "no-referrer".parse().expect("header"));
            r
        }
        Ok(None) => message(
            nav,
            StatusCode::GONE,
            "Link đã hết hạn",
            "Link theo dõi này đã hết hạn hoặc đã bị thu hồi.",
            "/",
        ),
        Err(e) => e.into_response(),
    }
}

async fn recipient_view(
    State(st): State<AppState>,
    v: Viewer,
    Path(token): Path<String>,
) -> Response {
    recipient_page(&st, &v, &token, false).await
}

/// FR-RCV-003: người nhận bấm "Đã nhận được tiền" → báo cho người gửi.
async fn recipient_received(
    State(st): State<AppState>,
    v: Viewer,
    Path(token): Path<String>,
    Form(f): Form<CsrfForm>,
) -> Response {
    if v.check_csrf(&f.csrf).is_ok() {
        if let Ok(Some(l)) = load_public_link(&st, &token).await {
            if l.received_at.is_none() {
                let _ = sqlx::query("update recipient_links set received_at = now() where id = $1")
                    .bind(l.id)
                    .execute(&st.pool)
                    .await;
                let who = if l.recipient_label.is_empty() {
                    "Người nhà".to_string()
                } else {
                    l.recipient_label.clone()
                };
                let body = format!(
                    "Wischeck: {who} đã xác nhận nhận được tiền gửi qua {}.",
                    l.provider
                );
                let _ = notify::enqueue(
                    &st,
                    l.user_id,
                    &["TELEGRAM".to_string(), "EMAIL".to_string()],
                    "Wischeck: người nhà đã nhận tiền",
                    &body,
                )
                .await;
            }
        }
    }
    recipient_page(&st, &v, &token, true).await
}

// ---------------------------------------------------------------------------
// Xuất / xóa dữ liệu (FR-AUTH-005)
// ---------------------------------------------------------------------------

async fn export(State(st): State<AppState>, v: Viewer) -> Response {
    let u = member!(v, "/tai-khoan");
    done(async {
        let alerts: Vec<(String, Option<Decimal>, Vec<String>, String)> = sqlx::query_as("select kind, threshold, channels, status from alerts where user_id = $1").bind(u.id).fetch_all(&st.pool).await?;
        let reminders: Vec<(i32, Decimal, Vec<String>)> = sqlx::query_as("select payday, amount, channels from reminders where user_id = $1").bind(u.id).fetch_all(&st.pool).await?;
        let channels: Vec<(String, String)> = sqlx::query_as("select kind, status from notification_channels where user_id = $1").bind(u.id).fetch_all(&st.pool).await?;
        let body = serde_json::json!({
            "email": u.email, "display_name": u.display_name, "timezone": u.timezone,
            "alerts": alerts.iter().map(|a| serde_json::json!({"kind": a.0, "threshold": a.1, "channels": a.2, "status": a.3})).collect::<Vec<_>>(),
            "reminders": reminders.iter().map(|r| serde_json::json!({"payday": r.0, "amount": r.1, "channels": r.2})).collect::<Vec<_>>(),
            "channels": channels.iter().map(|c| serde_json::json!({"kind": c.0, "status": c.1})).collect::<Vec<_>>(),
            "exported_at": Utc::now(),
        });
        Ok(([(header::CONTENT_TYPE, "application/json; charset=utf-8"), (header::CONTENT_DISPOSITION, "attachment; filename=\"wischeck-du-lieu.json\"")], serde_json::to_string_pretty(&body).unwrap_or_default()).into_response())
    }
    .await)
}

#[derive(Deserialize)]
struct DeleteForm {
    csrf: String,
    confirm: String,
}

async fn delete_account(
    State(st): State<AppState>,
    v: Viewer,
    jar: CookieJar,
    Form(f): Form<DeleteForm>,
) -> Response {
    let u = member!(v, "/tai-khoan");
    done(
        async {
            v.check_csrf(&f.csrf)?;
            if f.confirm.trim().to_lowercase() != u.email {
                return Err(AppError::field(
                    "confirm",
                    "MISMATCH",
                    "Nhập đúng email của bạn để xác nhận xóa tài khoản.",
                ));
            }
            sqlx::query("delete from users where id = $1")
                .bind(u.id)
                .execute(&st.pool)
                .await?;
            Ok((
                jar.remove(Cookie::build(crate::auth::SESSION_COOKIE).path("/")),
                Redirect::to("/?da-xoa=1"),
            )
                .into_response())
        }
        .await,
    )
}

// ---------------------------------------------------------------------------
// Webhook Telegram (khi chạy có địa chỉ công khai)
// ---------------------------------------------------------------------------

async fn telegram_webhook(
    State(st): State<AppState>,
    headers: axum::http::HeaderMap,
    axum::Json(upd): axum::Json<notify::TgUpdate>,
) -> Response {
    let expected = std::env::var("TELEGRAM_WEBHOOK_SECRET").unwrap_or_default();
    let got = headers
        .get("X-Telegram-Bot-Api-Secret-Token")
        .and_then(|h| h.to_str().ok())
        .unwrap_or_default();
    if expected.is_empty() || got != expected {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    if let Err(e) = notify::handle_telegram(&st, upd).await {
        tracing::warn!(error = %e, "webhook Telegram lỗi");
    }
    StatusCode::OK.into_response()
}
