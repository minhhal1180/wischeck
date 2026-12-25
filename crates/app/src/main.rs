//! Binary `wischeck`: trang HTML + JSON API `/api/v1` + job nền, trong một tiến trình.
//!
//! Lệnh:
//! - `wischeck` hoặc `wischeck serve` — chạy máy chủ web
//! - `wischeck seed` — tạo dữ liệu mẫu (nếu CSDL trống)
//! - `wischeck poll-fx` — kéo tỷ giá thị trường một lần
//! - `wischeck ingest` — kéo dữ liệu thật (Wise, Vietcombank, DCOM, Brastel) một lần
//! - `wischeck backfill [ngày]` — nạp ngược lịch sử tỷ giá (mặc định 90 ngày)

mod account;
mod admin;
mod api;
mod auth;
mod cache;
mod card;
mod config;
mod content;
mod db;
mod dto;
mod error;
mod fmt;
mod ingest;
mod jobs;
mod mailer;
mod notify;
mod ratelimit;
mod scrape;
mod seed;
mod service;
mod state;
mod tools;
mod views;
mod web;

use anyhow::Context;
use axum::Router;
use sqlx::postgres::PgPoolOptions;
use state::AppState;
use std::sync::Arc;
use tower_http::compression::CompressionLayer;
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;

pub fn build_router(st: AppState) -> Router {
    use axum::middleware::{from_fn, from_fn_with_state};
    let static_dir = st.config.static_dir.clone();
    let accounts = if st.config.accounts_enabled {
        account::router()
    } else {
        Router::new()
    };
    Router::new()
        .merge(web::router())
        .merge(auth::router())
        .merge(admin::router().layer(from_fn_with_state(st.clone(), cache::bump_on_admin_write)))
        .merge(tools::router())
        .merge(accounts)
        .merge(content::router())
        .nest("/api/v1", api::router())
        .nest_service("/static", ServeDir::new(static_dir))
        .fallback(not_found)
        .layer(from_fn(auth::csrf_cookie))
        .layer(CompressionLayer::new())
        .layer(from_fn_with_state(st.clone(), ratelimit::middleware))
        .layer(TraceLayer::new_for_http())
        .with_state(st)
}

async fn not_found(
    axum::extract::State(st): axum::extract::State<AppState>,
    v: auth::Viewer,
) -> axum::response::Response {
    views::message(
        v.nav(&st, "compare"),
        axum::http::StatusCode::NOT_FOUND,
        "Không tìm thấy trang",
        "Trang bạn tìm không tồn tại hoặc đã được chuyển đi.",
        "/",
    )
}

async fn init() -> anyhow::Result<AppState> {
    let config = config::Config::from_env()?;
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(&config.database_url)
        .await
        .context("không kết nối được PostgreSQL")?;
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .context("chạy migration thất bại")?;
    let http = reqwest::Client::builder()
        .user_agent("wischeck/0.1 (academic project)")
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    let limiter = Arc::new(ratelimit::RateLimiter::new(
        config.rate_limit_heavy,
        config.rate_limit_get,
    ));
    Ok(AppState {
        pool,
        config: Arc::new(config),
        http,
        limiter,
        compare_cache: Arc::default(),
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,sqlx=warn,tower_http=info".into()),
        )
        .init();

    let args: Vec<String> = std::env::args().collect();
    let cmd = args.get(1).map(String::as_str).unwrap_or("serve");
    let st = init().await?;
    match cmd {
        "seed" => {
            let created = seed::run(&st).await?;
            println!(
                "{}",
                if created {
                    "Đã tạo dữ liệu mẫu."
                } else {
                    "CSDL đã có dữ liệu, bỏ qua."
                }
            );
        }
        "make-admin" => {
            let email = args
                .get(2)
                .context("cú pháp: wischeck make-admin <email> [ADMIN|DATA_OPS]")?;
            let role = args.get(3).map(String::as_str).unwrap_or("ADMIN");
            anyhow::ensure!(
                role == "ADMIN" || role == "DATA_OPS",
                "vai trò phải là ADMIN hoặc DATA_OPS"
            );
            admin::set_role(&st.pool, email, role).await?;
            println!("Đã cấp quyền {role} cho {email}.");
        }
        "poll-fx" => println!("Đã thêm {} tỷ giá.", jobs::poll_fx(&st).await?),
        "ingest" => {
            ingest::apply_data_mode(&st).await?;
            println!("Wise: {} báo giá.", ingest::ingest_wise(&st).await?);
            println!(
                "Vietcombank: {}",
                if ingest::ingest_vcb(&st).await? {
                    "đã thêm tỷ giá mới"
                } else {
                    "không đổi"
                }
            );
            for (name, res) in [
                ("DCOM", scrape::scrape_dcom(&st).await),
                ("Brastel", scrape::scrape_brastel(&st).await),
                ("E9pay", scrape::scrape_e9pay(&st).await),
                ("Cross", scrape::scrape_cross(&st).await),
            ] {
                match res {
                    Ok(new) => println!(
                        "{name}: {}",
                        if new {
                            "đã thêm tỷ giá mới"
                        } else {
                            "không đổi"
                        }
                    ),
                    Err(e) => println!("{name}: lỗi — {e:#}"),
                }
            }
        }
        "backfill" => {
            let days = args.get(2).and_then(|d| d.parse().ok()).unwrap_or(90);
            println!("Đã nạp {} điểm lịch sử.", jobs::backfill(&st, days).await?);
        }
        "serve" => {
            jobs::spawn(st.clone());
            let addr = st.config.bind_addr.clone();
            let listener = tokio::net::TcpListener::bind(&addr)
                .await
                .with_context(|| format!("không mở được cổng {addr}"))?;
            tracing::info!(%addr, demo = st.config.demo_mode, "wischeck đang chạy");
            let app =
                build_router(st).into_make_service_with_connect_info::<std::net::SocketAddr>();
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
        }
        other => {
            anyhow::bail!("lệnh không hợp lệ: {other} (serve | seed | make-admin <email> | poll-fx | ingest | backfill [ngày])")
        }
    }
    Ok(())
}

#[cfg(test)]
mod http_tests {
    use super::*;
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use http_body_util::BodyExt;
    use sqlx::PgPool;
    use tower::ServiceExt;

    async fn app(pool: PgPool) -> (Router, AppState) {
        let st = AppState {
            pool,
            config: Arc::new(config::Config::for_test()),
            http: reqwest::Client::new(),
            limiter: Arc::new(ratelimit::RateLimiter::new(0, 0)),
            compare_cache: Arc::default(),
        };
        assert!(seed::run(&st).await.expect("seed"));
        (build_router(st.clone()), st)
    }

    async fn body_json(res: axum::response::Response) -> serde_json::Value {
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        serde_json::from_slice(&bytes).expect("json")
    }

    async fn post(app: &Router, uri: &str, json: &str) -> axum::response::Response {
        let req = Request::post(uri)
            .header("content-type", "application/json")
            .body(Body::from(json.to_string()))
            .expect("req");
        app.clone().oneshot(req).await.expect("response")
    }

    async fn get(app: &Router, uri: &str, htmx: bool) -> (StatusCode, String) {
        let mut b = Request::get(uri);
        if htmx {
            b = b.header("HX-Request", "true");
        }
        let res = app
            .clone()
            .oneshot(b.body(Body::empty()).expect("req"))
            .await
            .expect("response");
        let status = res.status();
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        (status, String::from_utf8_lossy(&bytes).into_owned())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn compare_ranks_by_receive_amount(pool: PgPool) {
        let (app, _) = app(pool).await;
        let res = post(
            &app,
            "/api/v1/quotes/compare",
            r#"{"corridor":"JP-VN-JPY-VND","mode":"SEND","amount":"100.000"}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::OK);
        let v = body_json(res).await;
        let results = v["results"].as_array().expect("results");
        assert_eq!(results.len(), 5);
        let names: Vec<&str> = results
            .iter()
            .map(|r| r["provider"]["name"].as_str().unwrap_or(""))
            .collect();
        assert_eq!(names, ["Demo D", "Demo B", "Demo A", "Demo C", "Demo B"]);
        // Demo D: phí 500 ¥ cộng thêm, tỷ giá 171,00 → 99.500 × 171 = 17.014.500 đ (SRS §3.4)
        let d = |x: &serde_json::Value| {
            x.as_str()
                .and_then(|s| s.parse::<rust_decimal::Decimal>().ok())
        };
        assert_eq!(
            d(&results[0]["receive_amount"]),
            Some(rust_decimal::Decimal::from(17_014_500))
        );
        assert_eq!(
            d(&results[0]["cost"]["total_cost_vnd"]),
            Some(rust_decimal::Decimal::from(185_500))
        );
        assert_eq!(
            d(&v["benchmark_receive"]),
            Some(rust_decimal::Decimal::from(17_200_000))
        );
        assert!(results[2]["summary_text"]
            .as_str()
            .unwrap_or("")
            .contains("Phí 0 đ nhưng tỷ giá thấp hơn thị trường 1,50%"));
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn invalid_amount_is_422_problem_json(pool: PgPool) {
        let (app, _) = app(pool).await;
        let res = post(
            &app,
            "/api/v1/quotes/compare",
            r#"{"corridor":"JP-VN-JPY-VND","amount":"abc"}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(res.headers()["content-type"], "application/problem+json");
        let v = body_json(res).await;
        assert_eq!(v["code"], "VALIDATION_FAILED");
        assert_eq!(v["errors"][0]["field"], "amount");
        let res = post(
            &app,
            "/api/v1/quotes/compare",
            r#"{"corridor":"XX","amount":"1"}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::NOT_FOUND);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn filters_hide_channels(pool: PgPool) {
        let (app, _) = app(pool).await;
        let res = post(
            &app,
            "/api/v1/quotes/compare",
            r#"{"corridor":"JP-VN-JPY-VND","amount":"100000","filters":{"payout":["MOMO"]}}"#,
        )
        .await;
        let v = body_json(res).await;
        assert_eq!(v["hidden_count"], 3);
        assert!(v["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["payout_method"] == "MOMO"));
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn revoked_license_removes_provider(pool: PgPool) {
        let (app, st) = app(pool).await;
        sqlx::query("update licenses set status = 'REVOKED' where provider_id = (select id from providers where slug = 'demo-d')").execute(&st.pool).await.unwrap();
        let v = body_json(
            post(
                &app,
                "/api/v1/quotes/compare",
                r#"{"corridor":"JP-VN-JPY-VND","amount":"100000"}"#,
            )
            .await,
        )
        .await;
        assert!(v["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["provider"]["slug"] != "demo-d"));
        assert_eq!(
            get(&app, "/nha-cung-cap/demo-d", false).await.0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            get(&app, "/nha-cung-cap/demo-b", false).await.0,
            StatusCode::OK
        );
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn html_pages_and_htmx_partial(pool: PgPool) {
        let (app, _) = app(pool).await;
        let (s, html) = get(&app, "/", false).await;
        assert_eq!(s, StatusCode::OK);
        assert!(html.contains("Người nhà nhận được bao nhiêu?"));
        assert!(html.contains("Nhận nhiều nhất"));
        let (s, part) = get(&app, "/so-sanh?amount=200.000&payout=MOMO", true).await;
        assert_eq!(s, StatusCode::OK);
        assert!(!part.contains("<html"), "htmx chỉ nhận phần kết quả");
        assert!(part.contains("đã ẩn 3 cách gửi"));
        let (s, _) = get(&app, "/bieu-do/JPY-VND", false).await;
        assert_eq!(s, StatusCode::OK);
        let h = body_json(
            app.clone()
                .oneshot(
                    Request::get("/api/v1/rates/mid/history?pair=JPY-VND&range=30d")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap(),
        )
        .await;
        let n = h["points"].as_array().unwrap().len();
        assert!((28..=30).contains(&n), "{n} điểm");
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn click_out_redirects_302(pool: PgPool) {
        let (app, st) = app(pool).await;
        let (pid,): (uuid::Uuid,) = sqlx::query_as("select id from products limit 1")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        let res = app
            .clone()
            .oneshot(
                Request::get(format!("/out/{pid}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::FOUND);
        assert!(res.headers()["location"]
            .to_str()
            .unwrap()
            .starts_with("https://example.com/"));
        let (n,): (i64,) = sqlx::query_as("select count(*) from click_outs")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert_eq!(n, 1);
    }

    // ----- Phiên & form -----

    const CSRF: &str = "testcsrf0123456789abcdef0123456789abcdef";

    async fn send(app: &Router, req: Request<Body>) -> (StatusCode, axum::http::HeaderMap, String) {
        let res = app.clone().oneshot(req).await.expect("response");
        let (status, headers) = (res.status(), res.headers().clone());
        let bytes = res.into_body().collect().await.expect("body").to_bytes();
        (
            status,
            headers,
            String::from_utf8_lossy(&bytes).into_owned(),
        )
    }

    fn cookie_header(session: Option<&str>) -> String {
        match session {
            Some(s) => format!("wc_csrf={CSRF}; wc_session={s}"),
            None => format!("wc_csrf={CSRF}"),
        }
    }

    async fn form(
        app: &Router,
        uri: &str,
        session: Option<&str>,
        body: &str,
    ) -> (StatusCode, axum::http::HeaderMap, String) {
        let body = if body.is_empty() {
            format!("csrf={CSRF}")
        } else {
            format!("csrf={CSRF}&{body}")
        };
        let req = Request::post(uri)
            .header("content-type", "application/x-www-form-urlencoded")
            .header("cookie", cookie_header(session))
            .body(Body::from(body))
            .expect("req");
        send(app, req).await
    }

    async fn page(app: &Router, uri: &str, session: Option<&str>) -> (StatusCode, String) {
        let req = Request::get(uri)
            .header("cookie", cookie_header(session))
            .body(Body::empty())
            .expect("req");
        let (s, _, b) = send(app, req).await;
        (s, b)
    }

    /// Đăng nhập bằng OTP (mã được chèn sẵn vào CSDL) và trả token phiên.
    async fn login(app: &Router, st: &AppState, email: &str) -> String {
        sqlx::query("insert into otp_codes (email, code_hash, expires_at) values ($1, $2, now() + interval '10 minutes')")
            .bind(email)
            .bind(auth::sha256_hex(&format!("{email}:123456")))
            .execute(&st.pool)
            .await
            .unwrap();
        let (s, h, _) = form(
            app,
            "/dang-nhap/xac-minh",
            None,
            &format!("email={email}&code=123456&next=/tai-khoan"),
        )
        .await;
        assert_eq!(s, StatusCode::SEE_OTHER);
        assert_eq!(h["location"], "/tai-khoan");
        let set = h
            .get_all("set-cookie")
            .iter()
            .map(|v| v.to_str().unwrap().to_string())
            .find(|c| c.starts_with("wc_session="))
            .expect("session cookie");
        set.trim_start_matches("wc_session=")
            .split(';')
            .next()
            .unwrap()
            .to_string()
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn otp_login_and_account_pages(pool: PgPool) {
        let (app, st) = app(pool).await;
        let (s, _) = page(&app, "/tai-khoan", None).await;
        assert_eq!(
            s,
            StatusCode::SEE_OTHER,
            "chưa đăng nhập thì chuyển tới trang đăng nhập"
        );
        // Sai mã thì không đăng nhập được.
        let (s, _, b) = form(
            &app,
            "/dang-nhap/xac-minh",
            None,
            "email=a@b.vn&code=000000",
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("Mã đã hết hạn") || b.contains("Mã không đúng"));
        let session = login(&app, &st, "tuan@example.com").await;
        for uri in [
            "/tai-khoan",
            "/tai-khoan/canh-bao",
            "/tai-khoan/nhac-nho",
            "/tai-khoan/nguoi-nhan",
        ] {
            let (s, b) = page(&app, uri, Some(&session)).await;
            assert_eq!(s, StatusCode::OK, "{uri}");
            assert!(b.contains("Tài khoản") || b.contains("Cảnh báo"), "{uri}");
        }
        // Form thiếu CSRF bị từ chối.
        let req = Request::post("/tai-khoan")
            .header("content-type", "application/x-www-form-urlencoded")
            .header("cookie", cookie_header(Some(&session)))
            .body(Body::from("csrf=sai&timezone=Asia/Tokyo"))
            .unwrap();
        let (s, _, _) = send(&app, req).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
        // Thành viên thường không vào được trang quản trị.
        assert_eq!(
            page(&app, "/admin", Some(&session)).await.0,
            StatusCode::FORBIDDEN
        );
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn accounts_disabled_leaves_only_admin_login(pool: PgPool) {
        let (_, mut st) = app(pool).await;
        let mut cfg = (*st.config).clone();
        cfg.accounts_enabled = false;
        st.config = Arc::new(cfg);
        let app = build_router(st.clone());
        // Người xem không thấy đăng nhập hay tài khoản ở đâu.
        for uri in ["/", "/cong-cu", "/uu-dai"] {
            let (s, b) = page(&app, uri, None).await;
            assert_eq!(s, StatusCode::OK, "{uri}");
            assert!(!b.contains("Đăng nhập"), "{uri}");
            assert!(!b.contains("/tai-khoan"), "{uri}");
        }
        for uri in ["/tai-khoan", "/dang-nhap", "/r/abc"] {
            let (s, _) = page(&app, uri, None).await;
            assert_eq!(s, StatusCode::NOT_FOUND, "{uri}");
        }
        // Email không có quyền: không tạo mã, trả lời giống hệt email có quyền.
        let (s, _, b) = form(
            &app,
            "/dang-nhap/otp",
            None,
            "email=khach@example.com&next=/admin",
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("Nếu email này có quyền quản trị"));
        let (n,): (i64,) = sqlx::query_as("select count(*) from otp_codes")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert_eq!(n, 0);
        // Có mã đúng cũng không vào được và không tạo tài khoản.
        sqlx::query("insert into otp_codes (email, code_hash, expires_at) values ('khach@example.com', $1, now() + interval '10 minutes')")
            .bind(auth::sha256_hex("khach@example.com:123456"))
            .execute(&st.pool)
            .await
            .unwrap();
        let (s, _, _) = form(
            &app,
            "/dang-nhap/xac-minh",
            None,
            "email=khach@example.com&code=123456&next=/admin",
        )
        .await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
        let (n,): (i64,) = sqlx::query_as("select count(*) from users")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert_eq!(n, 0);
        // Quản trị viên vẫn vào được qua /admin và có nút đăng xuất.
        let (s, _) = page(&app, "/dang-nhap?next=/admin", None).await;
        assert_eq!(s, StatusCode::OK);
        admin::set_role(&st.pool, "boss@example.com", "ADMIN")
            .await
            .unwrap();
        let session = login(&app, &st, "boss@example.com").await;
        let (s, b) = page(&app, "/admin", Some(&session)).await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("/dang-xuat") && !b.contains("/tai-khoan"));
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn admin_maker_checker_flow(pool: PgPool) {
        let (app, st) = app(pool).await;
        admin::set_role(&st.pool, "maker@example.com", "DATA_OPS")
            .await
            .unwrap();
        admin::set_role(&st.pool, "checker@example.com", "ADMIN")
            .await
            .unwrap();
        let maker = login(&app, &st, "maker@example.com").await;
        let checker = login(&app, &st, "checker@example.com").await;
        for uri in [
            "/admin",
            "/admin/providers",
            "/admin/promos",
            "/admin/holidays",
            "/admin/reports",
            "/admin/guides",
            "/admin/licensed",
            "/admin/users",
            "/admin/audit",
        ] {
            assert_eq!(
                page(&app, uri, Some(&maker)).await.0,
                StatusCode::OK,
                "{uri}"
            );
        }
        // Tạo nhà cung cấp mới.
        let (s, h, _) = form(
            &app,
            "/admin/providers",
            Some(&maker),
            "slug=moi-test&name=Moi+Test",
        )
        .await;
        assert_eq!(s, StatusCode::SEE_OTHER);
        assert!(h["location"]
            .to_str()
            .unwrap()
            .starts_with("/admin/providers/"));
        // Tỷ giá lệch > 5% so với thị trường → chờ duyệt (BR-19).
        let (pid,): (uuid::Uuid,) = sqlx::query_as("select id from products limit 1")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        let (s, _, b) = form(
            &app,
            &format!("/admin/products/{pid}/rates"),
            Some(&maker),
            "rate=100&min_amount=0",
        )
        .await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("chờ một người khác duyệt"));
        let (rid,): (i64,) =
            sqlx::query_as("select id from provider_rates where status = 'QUARANTINED'")
                .fetch_one(&st.pool)
                .await
                .unwrap();
        let (s, _, _) = form(
            &app,
            &format!("/admin/rates/{rid}/approve"),
            Some(&maker),
            "",
        )
        .await;
        assert_eq!(
            s,
            StatusCode::UNPROCESSABLE_ENTITY,
            "người nhập không được tự duyệt"
        );
        let (s, _, _) = form(
            &app,
            &format!("/admin/rates/{rid}/approve"),
            Some(&checker),
            "",
        )
        .await;
        assert_eq!(s, StatusCode::SEE_OTHER);
        let (status,): (String,) =
            sqlx::query_as("select status from provider_rates where id = $1")
                .bind(rid)
                .fetch_one(&st.pool)
                .await
                .unwrap();
        assert_eq!(status, "PUBLISHED");
        let (n,): (i64,) = sqlx::query_as("select count(*) from audit_logs")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert!(n >= 3);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn alert_fires_once_with_hysteresis(pool: PgPool) {
        let (app, st) = app(pool).await;
        let session = login(&app, &st, "alert@example.com").await;
        let (s, _, _) = form(
            &app,
            "/tai-khoan/canh-bao",
            Some(&session),
            "kind=MID_RATE_ABOVE&threshold=170,5&channels=EMAIL",
        )
        .await;
        assert_eq!(s, StatusCode::SEE_OTHER);
        let (th,): (rust_decimal::Decimal,) = sqlx::query_as("select threshold from alerts")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert_eq!(th, rust_decimal::Decimal::new(1705, 1));
        // Tỷ giá mẫu 172,00 ≥ 170,5 → kích hoạt đúng 1 lần, lần đánh giá sau không gửi lại.
        assert_eq!(
            notify::evaluate_alerts(&st, chrono::Utc::now())
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            notify::evaluate_alerts(&st, chrono::Utc::now())
                .await
                .unwrap(),
            0
        );
        let (n,): (i64,) = sqlx::query_as("select count(*) from notifications where kind = 'EMAIL' and address = 'alert@example.com'").fetch_one(&st.pool).await.unwrap();
        assert_eq!(n, 1);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn recipient_link_round_trip(pool: PgPool) {
        let (app, st) = app(pool).await;
        let session = login(&app, &st, "sender@example.com").await;
        let (pid,): (uuid::Uuid,) = sqlx::query_as("select id from products limit 1")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        let (s, _, b) = form(&app, "/tai-khoan/nguoi-nhan", Some(&session), &format!("product_id={pid}&submitted_at=2027-06-19T21:00&recipient_label=M%E1%BA%B9&ttl_days=7&expected_vnd=16.900.000&show_amount=on")).await;
        assert_eq!(s, StatusCode::OK);
        let token = b
            .split("/r/")
            .nth(1)
            .and_then(|x| x.split('"').next())
            .expect("link")
            .to_string();
        let (s, b) = page(&app, &format!("/r/{token}"), None).await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("Mẹ") && b.contains("16.900.000"));
        let (s, _, b) = form(&app, &format!("/r/{token}/da-nhan"), None, "").await;
        assert_eq!(s, StatusCode::OK);
        assert!(b.contains("Đã xác nhận nhận tiền"));
        let (n,): (i64,) = sqlx::query_as("select count(*) from notifications")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert_eq!(n, 1, "chỉ email (chưa kết nối Telegram)");
        assert_eq!(
            page(&app, "/r/khong-ton-tai-token-nay", None).await.0,
            StatusCode::GONE
        );
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn public_pages_tools_and_card(pool: PgPool) {
        let (app, st) = app(pool).await;
        for uri in [
            "/cong-cu",
            "/cong-cu/gop-don",
            "/cong-cu/chia-luong?amount=2.000.000",
            "/cong-cu/quy-doi-luong?ot=20",
            "/phuong-phap",
            "/uu-dai",
            "/kiem-tra",
            "/huong-dan",
            "/huong-dan/chup-the-ngoai-kieu-ekyc",
            "/dang-nhap",
        ] {
            let (s, b) = page(&app, uri, None).await;
            assert_eq!(s, StatusCode::OK, "{uri}");
            assert!(b.contains("wischeck"), "{uri}");
        }
        assert!(page(&app, "/cong-cu/chia-luong?amount=2.000.000", None)
            .await
            .1
            .contains("Chia 2 phần"));
        let (s, b) = page(&app, "/khong-co-trang-nay", None).await;
        assert_eq!(s, StatusCode::NOT_FOUND);
        assert!(b.contains("Không tìm thấy trang"));
        assert!(page(&app, "/kiem-tra?q=Demo+B", None)
            .await
            .1
            .contains("Có trong danh sách được cấp phép"));
        assert!(page(&app, "/kiem-tra?q=0901234567", None)
            .await
            .1
            .contains("không phải tổ chức được cấp phép"));
        // Phiếu PNG từ một lượt so sánh thật.
        let v = body_json(
            post(
                &app,
                "/api/v1/quotes/compare",
                r#"{"corridor":"JP-VN-JPY-VND","amount":"100000"}"#,
            )
            .await,
        )
        .await;
        let (cid, pid) = (
            v["comparison_id"].as_str().unwrap().to_string(),
            v["results"][0]["product_id"].as_str().unwrap().to_string(),
        );
        assert_eq!(
            page(
                &app,
                &format!("/c/{cid}/phieu?product={pid}&label=M%E1%BA%B9"),
                None
            )
            .await
            .0,
            StatusCode::OK
        );
        let res = app
            .clone()
            .oneshot(
                Request::get(format!("/c/{cid}/card.png?product={pid}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let png = res.into_body().collect().await.unwrap().to_bytes();
        assert_eq!(&png[..4], b"\x89PNG");
        // Báo sai giá 3 lần → gắn nhãn "Đang kiểm tra lại" (BR-21).
        for _ in 0..3 {
            let (s, _, _) = form(
                &app,
                "/bao-sai-gia",
                None,
                &format!("product={pid}&reason=RATE_DIFFERENT&observed_rate=150"),
            )
            .await;
            assert_eq!(s, StatusCode::OK);
        }
        let (flag,): (bool,) = sqlx::query_as("select under_review from products where id = $1")
            .bind(uuid::Uuid::parse_str(&pid).unwrap())
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert!(flag);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn cached_compare_still_gets_own_id_and_record(pool: PgPool) {
        let (app, st) = app(pool).await;
        let body = r#"{"corridor":"JP-VN-JPY-VND","amount":"100000"}"#;
        let a = body_json(post(&app, "/api/v1/quotes/compare", body).await).await;
        let b = body_json(post(&app, "/api/v1/quotes/compare", body).await).await;
        let (ida, idb) = (
            a["comparison_id"].as_str().unwrap_or(""),
            b["comparison_id"].as_str().unwrap_or(""),
        );
        assert!(!ida.is_empty() && ida != idb);
        assert_eq!(a["results"], {
            // Kết quả giống hệt nhau, chỉ khác link click-out (mang cid riêng).
            let mut r = b["results"].clone();
            for q in r.as_array_mut().expect("results") {
                let url = q["click_out_url"].as_str().unwrap_or("").replace(idb, ida);
                q["click_out_url"] = serde_json::Value::String(url);
            }
            r
        });
        assert!(b["results"][0]["click_out_url"]
            .as_str()
            .unwrap_or("")
            .ends_with(idb));
        let (n,): (i64,) = sqlx::query_as("select count(*) from comparisons")
            .fetch_one(&st.pool)
            .await
            .unwrap();
        assert_eq!(n, 2);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn admin_write_invalidates_compare_cache(pool: PgPool) {
        let (_, st) = app(pool).await;
        let v0 = st.compare_cache.version();
        let app = build_router(st.clone());
        // GET vào /admin không phải thao tác ghi: cache giữ nguyên.
        let (status, _) = get(&app, "/admin", false).await;
        assert!(status.is_redirection());
        assert_eq!(st.compare_cache.version(), v0);
        jobs::demo_refresh_provider_rates(&st).await.unwrap();
        assert_eq!(st.compare_cache.version(), v0 + 1);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn rate_limit_returns_429(pool: PgPool) {
        let (_, mut st) = app(pool).await;
        st.limiter = Arc::new(ratelimit::RateLimiter::new(2, 0));
        let app = build_router(st);
        let body = r#"{"corridor":"JP-VN-JPY-VND","amount":"100000"}"#;
        for _ in 0..2 {
            let res = post(&app, "/api/v1/quotes/compare", body).await;
            assert_eq!(res.status(), StatusCode::OK);
        }
        let res = post(&app, "/api/v1/quotes/compare", body).await;
        assert_eq!(res.status(), StatusCode::TOO_MANY_REQUESTS);
        assert!(res.headers().contains_key("retry-after"));
        assert_eq!(body_json(res).await["code"], "RATE_LIMITED");
        // GET thường (nhóm khác, giới hạn 0 = tắt) và file tĩnh vẫn qua.
        assert_eq!(get(&app, "/", false).await.0, StatusCode::OK);
        let (status, _) = get(&app, "/so-sanh?amount=100000", false).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn filters_lock_methods_without_providers(pool: PgPool) {
        let (app, _) = app(pool).await;
        let (_, html) = get(&app, "/", false).await;
        let locked = |value: &str| {
            let tag = html
                .split_once(&format!("value=\"{value}\""))
                .and_then(|(_, rest)| rest.split_once('>'))
                .map(|(tag, _)| tag)
                .expect("có ô lọc");
            tag.contains("disabled")
        };
        // Dữ liệu mẫu có chuyển khoản, thẻ, cửa hàng tiện lợi; chưa hãng nào nhận tiền mặt tại ATM.
        assert!(!locked("BANK_TRANSFER") && !locked("CONVENIENCE_STORE"));
        assert!(!locked("MOMO") && !locked("CASH_PICKUP"));
        assert!(locked("ATM_CASH") && locked("ZALOPAY"));
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn auto_promo_follows_provider_page(pool: PgPool) {
        let (app, st) = app(pool).await;
        let (product,): (uuid::Uuid,) = sqlx::query_as(
            "select p.id from products p join providers v on v.id = p.provider_id where v.slug = 'demo-d'",
        )
        .fetch_one(&st.pool)
        .await
        .unwrap();
        let promo = ingest::AutoPromo {
            title: "Miễn phí lần chuyển đầu tiên",
            kind: "FEE_WAIVER",
            value: rust_decimal::Decimal::ZERO,
            new_customer_only: true,
            terms: "Theo trang của hãng".into(),
            source_url: "https://example.com/",
        };
        let sync = |on: bool| ingest::sync_promo(&st.pool, product, on.then_some(&promo));
        let status = || async {
            let rows: Vec<(String,)> = sqlx::query_as(
                "select status from promos where product_id = $1 and origin = 'AUTO'",
            )
            .bind(product)
            .fetch_all(&st.pool)
            .await
            .unwrap();
            rows.into_iter().map(|r| r.0).collect::<Vec<_>>().join(",")
        };
        // Lần đầu thêm mới, lần sau chỉ gia hạn (không nhân đôi).
        assert!(sync(true).await.unwrap());
        assert!(!sync(true).await.unwrap());
        assert_eq!(status().await, "ACTIVE");
        let (_, html) = get(&app, "/uu-dai", false).await;
        assert!(html.contains("Đang có trên trang của hãng"));
        // Hãng gỡ ưu đãi thì ngừng; đăng lại thì bật lại.
        assert!(sync(false).await.unwrap());
        assert_eq!(status().await, "EXPIRED");
        sync(true).await.unwrap();
        assert_eq!(status().await, "ACTIVE");
        // Quản trị viên tắt tay thì không tự bật lại.
        sqlx::query("update promos set status = 'EXPIRED' where product_id = $1")
            .bind(product)
            .execute(&st.pool)
            .await
            .unwrap();
        sync(true).await.unwrap();
        assert_eq!(status().await, "EXPIRED");
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn receive_mode_highlights_amount_to_pay(pool: PgPool) {
        let (app, _) = app(pool).await;
        let main_amount = |html: &str| {
            html.split_once("<p class=\"recv\">")
                .and_then(|(_, r)| r.split_once("</p>"))
                .map(|(a, _)| a.to_string())
                .expect("có thẻ kết quả")
        };
        let (_, html) = get(&app, "/so-sanh?mode=RECEIVE&amount=10000000", true).await;
        assert!(main_amount(&html).ends_with('¥'), "{}", main_amount(&html));
        assert!(html.contains("Bạn phải trả") && html.contains("Trả ít nhất"));
        assert!(html.contains("<p class=\"num\">Người nhà nhận 10.0"));
        assert!(!html.contains("Nhận nhiều nhất"));
        let (_, html) = get(&app, "/so-sanh?mode=SEND&amount=100000", true).await;
        assert!(main_amount(&html).ends_with('đ'), "{}", main_amount(&html));
        assert!(html.contains("Nhận nhiều nhất") && !html.contains("Bạn phải trả"));
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn one_card_per_provider(pool: PgPool) {
        let (app, st) = app(pool).await;
        // Demo B có 2 cách gửi: chỉ một thẻ, cách còn lại nằm trong mục mở rộng của thẻ đó.
        let (_, html) = get(&app, "/so-sanh?amount=100000", true).await;
        assert_eq!(html.matches("<article").count(), 4);
        assert_eq!(html.matches(">Demo B</a></h3>").count(), 1);
        assert!(html.contains("4 hãng, 5 cách gửi"));
        assert!(html.contains("1 cách gửi khác của Demo B"));
        assert!(html.contains("so với cách tốt nhất của hãng"));
        assert!(html.contains(">#4</span>") && !html.contains(">#5</span>"));
        // Lọc còn một cách thì cách đó lên thẻ, không còn mục mở rộng.
        let (_, html) = get(&app, "/so-sanh?amount=100000&payout=CASH_PICKUP", true).await;
        assert!(!html.contains("cách gửi khác của"));

        // Cùng số tiền thì cách về sớm hơn là cách chính.
        let req = dto::CompareRequest {
            corridor: "JP-VN-JPY-VND".into(),
            mode: dto::ModeDto::Send,
            amount: "100000".into(),
            filters: dto::Filters::default(),
            apply_promos: false,
        };
        let now = chrono::Utc::now();
        let mut results = service::compare(&st, &req, now, false)
            .await
            .unwrap()
            .results;
        let mut sooner = results[1].clone();
        sooner.product_id = "ve-som-hon".into();
        sooner.eta.latest -= chrono::Duration::hours(1);
        results.insert(2, sooner);
        let rows = web::by_provider(&results);
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[1].0, 2);
        assert_eq!(rows[1].2.product_id, "ve-som-hon");
        assert_eq!(rows[2].1.product_id, "ve-som-hon");
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn compare_includes_bank_reference(pool: PgPool) {
        let (app, st) = app(pool).await;
        sqlx::query("insert into bank_rates (bank, currency, captured_at, buy_transfer) values ('VIETCOMBANK', 'JPY', now(), 157.03)")
            .execute(&st.pool)
            .await
            .unwrap();
        let v = body_json(
            post(
                &app,
                "/api/v1/quotes/compare",
                r#"{"corridor":"JP-VN-JPY-VND","amount":"100000"}"#,
            )
            .await,
        )
        .await;
        assert_eq!(v["bank_reference"]["bank"], "Vietcombank");
        assert_eq!(
            v["bank_reference"]["receive_amount"]
                .as_str()
                .and_then(|x| x.parse::<rust_decimal::Decimal>().ok()),
            Some(rust_decimal::Decimal::from(15_703_000))
        );
        let (_, html) = get(&app, "/so-sanh?amount=100000", true).await;
        assert!(html.contains("Đổi qua ngân hàng (Vietcombank"), "{html}");
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn real_data_mode_hides_demo_providers(pool: PgPool) {
        let (_, mut st) = app(pool).await;
        let mut cfg = (*st.config).clone();
        cfg.demo_mode = false;
        st.config = Arc::new(cfg);
        ingest::apply_data_mode(&st).await.unwrap();
        let app = build_router(st.clone());
        // Không còn kênh nào (chưa kéo dữ liệu Wise trong test): API báo chưa có dữ liệu.
        let res = post(
            &app,
            "/api/v1/quotes/compare",
            r#"{"corridor":"JP-VN-JPY-VND","amount":"100000"}"#,
        )
        .await;
        assert_eq!(res.status(), StatusCode::SERVICE_UNAVAILABLE);
        let (_, html) = get(&app, "/", false).await;
        assert!(!html.contains("chế độ demo"));
        let (n,): (i64,) = sqlx::query_as(
            "select count(*) from licensed_entities where license_no like '%minh họa%'",
        )
        .fetch_one(&st.pool)
        .await
        .unwrap();
        assert_eq!(n, 0);
        // Bật lại demo thì nhà cung cấp mẫu hiện lại.
        let mut cfg = (*st.config).clone();
        cfg.demo_mode = true;
        st.config = Arc::new(cfg);
        ingest::apply_data_mode(&st).await.unwrap();
        let (k,): (i64,) = sqlx::query_as(
            "select count(*) from providers where slug like 'demo-%' and status = 'ACTIVE'",
        )
        .fetch_one(&st.pool)
        .await
        .unwrap();
        assert_eq!(k, 4);
    }
}
