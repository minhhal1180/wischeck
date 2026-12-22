//! Binary `wischeck`: trang HTML + JSON API `/api/v1` + job nền, trong một tiến trình.
//!
//! Lệnh:
//! - `wischeck` hoặc `wischeck serve` — chạy máy chủ web
//! - `wischeck seed` — tạo dữ liệu mẫu (nếu CSDL trống)
//! - `wischeck poll-fx` — kéo tỷ giá thị trường một lần
//! - `wischeck backfill [ngày]` — nạp ngược lịch sử tỷ giá (mặc định 90 ngày)

mod api;
mod config;
mod db;
mod dto;
mod error;
mod fmt;
mod jobs;
mod seed;
mod service;
mod state;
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
    let static_dir = st.config.static_dir.clone();
    Router::new()
        .merge(web::router())
        .nest("/api/v1", api::router())
        .nest_service("/static", ServeDir::new(static_dir))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(st)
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
    Ok(AppState {
        pool,
        config: Arc::new(config),
        http,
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
        "poll-fx" => println!("Đã thêm {} tỷ giá.", jobs::poll_fx(&st).await?),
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
            axum::serve(listener, build_router(st))
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
        }
        other => {
            anyhow::bail!("lệnh không hợp lệ: {other} (serve | seed | poll-fx | backfill [ngày])")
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
        assert!(part.contains("đã ẩn 3 kênh"));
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
}
