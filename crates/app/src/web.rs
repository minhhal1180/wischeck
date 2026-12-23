//! Trang HTML (Askama + htmx) theo quy chuẩn thiết kế `docs/05-quy-chuan-thiet-ke-frontend.md`.

use crate::auth::Viewer;
use crate::db::{self, enum_str};
use crate::dto::*;
use crate::error::AppError;
use crate::fmt;
use crate::service;
use crate::state::AppState;
use crate::views::{message, render, Nav};
use askama::Template;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::Router;
use axum_extra::extract::Query;
use chrono::Utc;
use domain::{PayInMethod, PayoutMethod, SpeedClass};
use rust_decimal::Decimal;
use serde::Deserialize;
use std::cmp::Reverse;

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/", get(index))
        .route("/so-sanh", get(index))
        .route("/nha-cung-cap/{slug}", get(provider_page))
        .route(
            "/bieu-do",
            get(|| async { axum::response::Redirect::to("/bieu-do/JPY-VND") }),
        )
        .route("/bieu-do/{pair}", get(chart_page))
        .route("/out/{product_id}", get(crate::api::click_out))
        .route("/healthz", get(|| async { "ok" }))
}

// ---------------------------------------------------------------------------
// View models (đã định dạng sẵn — template không tính toán)
// ---------------------------------------------------------------------------

pub struct Chip {
    pub id: String,
    pub name: &'static str,
    pub value: String,
    pub label: &'static str,
    pub checked: bool,
    /// Có hãng nào trên hành lang này dùng cách đó không (không có thì khóa ô lọc).
    pub available: bool,
}

pub struct CardView {
    pub product_id: String,
    pub rank: usize,
    pub best: bool,
    pub eligible: bool,
    pub provider_name: String,
    pub provider_slug: String,
    pub initial: String,
    pub logo: Option<String>,
    pub notice: Option<String>,
    pub method_line: String,
    /// Con số chính của thẻ: SEND là số VND người nhà nhận, RECEIVE là số ngoại tệ phải trả.
    pub amount_label: &'static str,
    pub amount: String,
    /// Dòng phụ ở chế độ RECEIVE: số VND người nhà nhận.
    pub amount_sub: Option<String>,
    pub best_label: &'static str,
    pub delta: Option<String>,
    pub summary: Option<String>,
    pub fee_line: String,
    pub rate_line: String,
    pub eta_line: String,
    pub eta_note: Option<&'static str>,
    pub eta_detail: String,
    pub speed_label: &'static str,
    pub licensed: bool,
    pub stale: Option<String>,
    pub promo: Option<String>,
    pub under_review: bool,
    pub bar_fee: String,
    pub bar_hidden: String,
    pub out_url: String,
    pub ineligible: Option<String>,
    pub cash_info: Option<String>,
    /// Các cách nộp/nhận khác của cùng hãng, nằm trong mục mở rộng của thẻ.
    pub alts: Vec<CardView>,
}

pub struct ResultsView {
    pub comparison_id: String,
    pub cards: Vec<CardView>,
    pub meta: String,
    pub mid_line: Option<String>,
    pub bank_line: Option<String>,
    pub notice: Option<String>,
    pub error: Option<String>,
    pub hidden_count: usize,
    pub disclaimer: &'static str,
}

#[derive(Template)]
#[template(path = "index.html")]
struct IndexPage {
    nav: Nav,
    trend: Option<String>,
    /// Cặp tiền của hành lang đang chọn (link biểu đồ).
    pair: String,
    corridors: Vec<(String, String, bool)>,
    amount: String,
    currency_code: String,
    mode_send: bool,
    apply_promos: bool,
    pay_in: Vec<Chip>,
    payout: Vec<Chip>,
    speed: Vec<Chip>,
    quick: Vec<(String, String)>,
    view: ResultsView,
}

#[derive(Template)]
#[template(path = "_results.html")]
struct ResultsPartial {
    view: ResultsView,
}

pub fn pay_in_label(m: PayInMethod) -> &'static str {
    match m {
        PayInMethod::BankTransfer => "Chuyển khoản",
        PayInMethod::DebitCard => "Thẻ ghi nợ",
        PayInMethod::CreditCard => "Thẻ tín dụng",
        PayInMethod::ConvenienceStore => "Cửa hàng tiện lợi",
        PayInMethod::AtmCash => "Tiền mặt tại ATM",
        PayInMethod::LocalEwallet => "Ví điện tử nước sở tại",
    }
}

pub fn payout_label(m: PayoutMethod) -> &'static str {
    match m {
        PayoutMethod::VnBankAccount => "Tài khoản ngân hàng VN",
        PayoutMethod::Momo => "MoMo",
        PayoutMethod::Zalopay => "ZaloPay",
        PayoutMethod::OtherEwallet => "Ví khác",
        PayoutMethod::CashPickup => "Tiền mặt tại quầy",
        PayoutMethod::HomeDelivery => "Giao tận nhà",
    }
}

/// Tên nước gửi bằng tiếng Việt.
pub fn country_vi(code: &str) -> &str {
    match code {
        "JP" => "Nhật Bản",
        "KR" => "Hàn Quốc",
        "CN" => "Trung Quốc",
        "TW" => "Đài Loan",
        other => other,
    }
}

fn speed_label(s: SpeedClass) -> &'static str {
    match s {
        SpeedClass::Instant => "Tức thì",
        SpeedClass::SameDay => "Trong ngày",
        SpeedClass::OneToThreeDays => "1–3 ngày",
    }
}

/// Nhãn ngắn cho lý do bị dời giờ (câu đầy đủ nằm ở thuộc tính `title`).
fn delay_label(e: eta::Explanation) -> Option<&'static str> {
    match e {
        eta::Explanation::Normal => None,
        eta::Explanation::AfterCutoff => Some("qua giờ chốt"),
        eta::Explanation::SourceNonBusinessDay => Some("nghỉ ở nước gửi"),
        eta::Explanation::PayoutNextBusinessDay => Some("ngoài giờ giải ngân VN"),
    }
}

/// Một dòng chi phí: "Mất ~187.000 đ (phí ~81.000 đ + tỷ giá ~106.000 đ)".
fn cost_line(r: &QuoteDto) -> Option<String> {
    let c = r.cost.as_ref().filter(|_| r.eligible)?;
    Some(if c.fx_markup_vnd < Decimal::ZERO {
        format!("Tỷ giá tốt hơn thị trường {}", fmt::pct(-c.markup_pct))
    } else if c.fee_cost_vnd.is_zero() {
        format!(
            "Mất {}, toàn bộ nằm trong tỷ giá",
            fmt::approx_vnd(c.total_cost_vnd)
        )
    } else {
        format!(
            "Mất {} (phí {} + tỷ giá {})",
            fmt::approx_vnd(c.total_cost_vnd),
            fmt::approx_vnd(c.fee_cost_vnd),
            fmt::approx_vnd(c.fx_markup_vnd)
        )
    })
}

fn ineligible_label(r: quote_engine::IneligibleReason) -> &'static str {
    use quote_engine::IneligibleReason::*;
    match r {
        BelowMin => "Dưới hạn mức tối thiểu mỗi lần",
        AboveMax => "Vượt hạn mức tối đa mỗi lần",
        NoFeeTier => "Không có biểu phí cho số tiền này",
        NoRate => "Chưa có tỷ giá",
        NotFeasible => "Số tiền quá nhỏ so với phí",
    }
}

/// Gom các cách gửi của cùng một hãng để mỗi hãng chỉ có một thẻ. Mỗi dòng là
/// `(hạng của hãng, cách chính, cách gửi)`; các dòng cùng hãng nằm liền nhau, cách chính đứng đầu.
/// Cách chính là cách lợi nhất, bằng tiền thì lấy cách về sớm hơn.
pub(crate) fn by_provider(results: &[QuoteDto]) -> Vec<(usize, &QuoteDto, &QuoteDto)> {
    let mut groups: Vec<Vec<&QuoteDto>> = Vec::new();
    for r in results {
        match groups
            .iter_mut()
            .find(|g| g[0].provider.slug == r.provider.slug)
        {
            Some(g) => g.push(r),
            None => groups.push(vec![r]),
        }
    }
    let mut rows = Vec::with_capacity(results.len());
    for (i, g) in groups.iter_mut().enumerate() {
        g.sort_by_key(|r| (!r.eligible, Reverse(r.delta_vs_best), r.eta.latest));
        let main = g[0];
        rows.extend(g.iter().map(|&r| (i + 1, main, r)));
    }
    rows
}

fn build_view(resp: &CompareResponse) -> ResultsView {
    let cur = resp.source_currency;
    let now = Utc::now();
    let rows = by_provider(&resp.results);
    let worst = rows
        .iter()
        .filter_map(|(_, main, _)| main.cost.as_ref().map(|c| c.total_cost_vnd))
        .max()
        .unwrap_or(Decimal::ONE)
        .max(Decimal::ONE);
    let pct_of = |x: Decimal| {
        format!(
            "{}",
            (x.max(Decimal::ZERO) / worst * Decimal::ONE_HUNDRED).round_dp(1)
        )
    };
    let views = rows
        .iter()
        .map(|&(rank, main, r)| {
            let (bar_fee, bar_hidden) = r
                .cost
                .as_ref()
                .map(|c| (pct_of(c.fee_cost_vnd), pct_of(c.fx_markup_vnd)))
                .unwrap_or(("0".into(), "0".into()));
            // Cách chính so với hãng đứng đầu; cách khác so với cách chính của cùng hãng.
            let (diff, base) = if std::ptr::eq(r, main) {
                (r.delta_vs_best, "#1")
            } else {
                (
                    r.delta_vs_best - main.delta_vs_best,
                    "cách tốt nhất của hãng",
                )
            };
            CardView {
                product_id: r.product_id.clone(),
                rank,
                best: rank == 1 && r.eligible,
                eligible: r.eligible,
                provider_name: r.provider.name.clone(),
                provider_slug: r.provider.slug.clone(),
                logo: r.provider.logo_url.clone(),
                notice: (!r.notice.is_empty()).then(|| r.notice.clone()),
                // Chữ cái đầu của từ cuối: "Wise" → "W", "Demo D" → "D".
                initial: r
                    .provider
                    .name
                    .split_whitespace()
                    .last()
                    .and_then(|w| w.chars().next())
                    .map(|c| c.to_uppercase().to_string())
                    .unwrap_or_default(),
                method_line: format!(
                    "{} → {}",
                    pay_in_label(r.pay_in_method),
                    payout_label(r.payout_method)
                ),
                amount_label: match resp.mode {
                    ModeDto::Send => "Người nhà nhận",
                    ModeDto::Receive => "Bạn phải trả",
                },
                amount: match resp.mode {
                    ModeDto::Send => fmt::vnd(r.receive_amount),
                    ModeDto::Receive => fmt::foreign(r.pay_amount, cur),
                },
                amount_sub: match resp.mode {
                    ModeDto::Send => None,
                    ModeDto::Receive => {
                        Some(format!("Người nhà nhận {}", fmt::vnd(r.receive_amount)))
                    }
                },
                best_label: match resp.mode {
                    ModeDto::Send => "Nhận nhiều nhất",
                    ModeDto::Receive => "Trả ít nhất",
                },
                delta: (r.eligible && diff < Decimal::ZERO).then(|| match resp.mode {
                    ModeDto::Send => format!("−{} so với {base}", fmt::vnd(-diff)),
                    ModeDto::Receive => {
                        format!("Trả thêm {} so với {base}", fmt::foreign(-diff, cur))
                    }
                }),
                summary: cost_line(r),
                fee_line: match resp.mode {
                    ModeDto::Send => format!("Phí {}", fmt::foreign(r.fee, cur)),
                    ModeDto::Receive => format!("Đã gồm phí {}", fmt::foreign(r.fee, cur)),
                },
                rate_line: format!("Tỷ giá {}", fmt::rate(r.rate)),
                eta_line: format!(
                    "Về trước {}",
                    fmt::when_short(r.eta.latest, now, eta::VN_TZ)
                ),
                eta_note: delay_label(r.eta.explanation_code),
                eta_detail: r.eta.explanation.clone(),
                speed_label: speed_label(r.eta.speed_class),
                licensed: r.provider.licensed,
                stale: (r.freshness.status == FreshnessStatus::Stale).then(|| {
                    format!(
                        "Có thể chưa cập nhật ({})",
                        fmt::ago(r.freshness.captured_at, now)
                    )
                }),
                promo: r.promo.as_ref().map(|p| {
                    if p.first_transfer_only {
                        format!("{} · chỉ lần đầu", p.title)
                    } else {
                        p.title.clone()
                    }
                }),
                under_review: r.under_review,
                bar_fee,
                bar_hidden,
                out_url: r.click_out_url.clone(),
                ineligible: r.ineligible_reason.map(|x| ineligible_label(x).to_string()),
                cash_info: (!r.cash_payin_info.is_empty()).then(|| r.cash_payin_info.clone()),
                alts: vec![],
            }
        })
        .collect::<Vec<_>>();
    let mut cards: Vec<CardView> = Vec::new();
    for mut v in views {
        match cards.last_mut() {
            Some(c) if c.rank == v.rank => {
                // Hướng dẫn nộp tiền mặt giống nhau thì chỉ hiện một lần trên thẻ.
                let repeated =
                    c.cash_info == v.cash_info || c.alts.iter().any(|a| a.cash_info == v.cash_info);
                if repeated {
                    v.cash_info = None;
                }
                c.alts.push(v);
            }
            _ => cards.push(v),
        }
    }
    let count = if rows.len() == cards.len() {
        format!("{} hãng", cards.len())
    } else {
        format!("{} hãng, {} cách gửi", cards.len(), rows.len())
    };
    let basis = match (resp.mode, resp.benchmark_receive) {
        (ModeDto::Send, Some(b)) => format!("theo giá thị trường nhận {}", fmt::vnd(b)),
        (ModeDto::Send, None) => format!("gửi {}", fmt::foreign(resp.amount, cur)),
        (ModeDto::Receive, _) => format!("người nhà nhận {}", fmt::vnd(resp.amount)),
    };
    let meta = format!("{count} · {basis}");
    ResultsView {
        comparison_id: resp.comparison_id.clone(),
        meta,
        mid_line: resp.mid_rate.as_ref().map(|m| {
            format!(
                "Thị trường: 1 {} = {} đ · {} · {}",
                cur.code(),
                fmt::rate(m.rate),
                m.source,
                fmt::ago(m.captured_at, now)
            )
        }),
        bank_line: resp.bank_reference.as_ref().map(|b| {
            let what = match (b.receive_amount, b.pay_amount) {
                (Some(r), _) => format!("nhận khoảng {}, chưa trừ", fmt::vnd(r)),
                (_, Some(p)) => format!("cần khoảng {}, chưa cộng", fmt::foreign(p, cur)),
                _ => "chưa tính".to_string(),
            };
            format!(
                "Đổi qua ngân hàng ({}, mua chuyển khoản 1 {} = {} đ): {} phí chuyển của ngân hàng",
                b.bank,
                cur.code(),
                fmt::rate(b.rate),
                what
            )
        }),
        notice: match &resp.mid_rate {
            None => Some("Tạm thời chưa có tỷ giá tham chiếu nên chưa tính được phí ẩn.".into()),
            Some(m) if m.stale => Some("Tỷ giá tham chiếu đã cũ nên tạm ẩn phần phí ẩn.".into()),
            _ => None,
        },
        error: None,
        hidden_count: resp.hidden_count,
        cards,
        disclaimer: service::DISCLAIMER,
    }
}

fn error_view(msg: String) -> ResultsView {
    ResultsView {
        comparison_id: String::new(),
        cards: vec![],
        meta: String::new(),
        mid_line: None,
        bank_line: None,
        notice: None,
        error: Some(msg),
        hidden_count: 0,
        disclaimer: service::DISCLAIMER,
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
pub struct CompareForm {
    corridor: Option<String>,
    mode: Option<String>,
    amount: Option<String>,
    #[serde(default)]
    pay_in: Vec<String>,
    #[serde(default)]
    payout: Vec<String>,
    #[serde(default)]
    speed: Vec<String>,
    promos: Option<String>,
}

fn chips<T: serde::Serialize + Copy + PartialEq>(
    name: &'static str,
    all: &[T],
    label: fn(T) -> &'static str,
    selected: &[T],
    available: impl Fn(&str) -> bool,
) -> Vec<Chip> {
    all.iter()
        .map(|&v| {
            let value = enum_str(&v);
            Chip {
                id: format!("{name}-{}", value.to_lowercase()),
                name,
                label: label(v),
                checked: selected.contains(&v),
                available: selected.contains(&v) || available(&value),
                value,
            }
        })
        .collect()
}

async fn index(
    State(st): State<AppState>,
    v: Viewer,
    headers: HeaderMap,
    Query(form): Query<CompareForm>,
) -> Response {
    let corridors = match db::corridors(&st.pool).await {
        Ok(c) if !c.is_empty() => c,
        Ok(_) => {
            return message(
                v.nav(&st, "compare"),
                StatusCode::SERVICE_UNAVAILABLE,
                "Chưa có dữ liệu",
                "Chưa có hành lang chuyển tiền nào. Quản trị viên cần chạy `wischeck seed` hoặc thêm dữ liệu.",
                "/",
            )
        }
        Err(e) => return AppError::from(e).into_response(),
    };
    let code = form
        .corridor
        .clone()
        .filter(|c| corridors.iter().any(|x| &x.code == c))
        .unwrap_or_else(|| corridors[0].code.clone());
    let corridor = corridors
        .iter()
        .find(|c| c.code == code)
        .cloned()
        .unwrap_or_else(|| corridors[0].clone());
    let cur = corridor.currency();
    let mode = if form.mode.as_deref() == Some("RECEIVE") {
        ModeDto::Receive
    } else {
        ModeDto::Send
    };
    let amount_raw = form
        .amount
        .clone()
        .filter(|a| !a.trim().is_empty())
        .unwrap_or_else(|| insights::format_int_vi(corridor.default_amount));
    let filters = Filters {
        pay_in: form
            .pay_in
            .iter()
            .filter_map(|s| db::parse_enum(s))
            .collect(),
        payout: form
            .payout
            .iter()
            .filter_map(|s| db::parse_enum(s))
            .collect(),
        speed: form
            .speed
            .iter()
            .filter_map(|s| db::parse_enum(s))
            .collect(),
    };
    let apply_promos = form.promos.as_deref() == Some("on");
    let req = CompareRequest {
        corridor: code.clone(),
        mode,
        amount: amount_raw.clone(),
        filters: filters.clone(),
        apply_promos,
    };

    let view = match service::compare(&st, &req, Utc::now(), true).await {
        Ok(resp) => build_view(&resp),
        Err(e) => error_view(e.user_message()),
    };

    if headers.contains_key("hx-request") {
        return render(&ResultsPartial { view });
    }

    use PayInMethod as I;
    use PayoutMethod as O;
    let quick_base = corridor.default_amount;
    let methods = db::corridor_methods(&st.pool, &corridor.code)
        .await
        .unwrap_or_default();
    let trend = service::trend(&st, &corridor.pair(), 30, Utc::now())
        .await
        .ok()
        .flatten()
        .map(|t| t.headline_vi);
    let page = IndexPage {
        nav: v.nav(&st, "compare"),
        trend,
        pair: corridor.pair(),
        corridors: corridors
            .iter()
            .map(|c| {
                (
                    c.code.clone(),
                    format!(
                        "{} ({} → VND)",
                        country_vi(&c.source_country),
                        c.source_currency
                    ),
                    c.code == code,
                )
            })
            .collect(),
        amount: amount_raw,
        currency_code: if mode == ModeDto::Send {
            cur.code().to_string()
        } else {
            "VND".into()
        },
        mode_send: mode == ModeDto::Send,
        apply_promos,
        pay_in: chips(
            "pay_in",
            &[
                I::BankTransfer,
                I::ConvenienceStore,
                I::DebitCard,
                I::AtmCash,
            ],
            pay_in_label,
            &filters.pay_in,
            |v| methods.is_empty() || methods.iter().any(|(i, _)| i == v),
        ),
        payout: chips(
            "payout",
            &[O::VnBankAccount, O::Momo, O::Zalopay, O::CashPickup],
            payout_label,
            &filters.payout,
            |v| methods.is_empty() || methods.iter().any(|(_, o)| o == v),
        ),
        speed: chips(
            "speed",
            &[
                SpeedClass::Instant,
                SpeedClass::SameDay,
                SpeedClass::OneToThreeDays,
            ],
            speed_label,
            &filters.speed,
            |_| true,
        ),
        quick: [Decimal::new(5, 1), Decimal::ONE, Decimal::TWO]
            .iter()
            .map(|m| {
                let v = cur.floor(quick_base * m);
                (insights::format_int_vi(v), insights::format_int_vi(v))
            })
            .collect(),
        view,
    };
    render(&page)
}

#[derive(Template)]
#[template(path = "provider.html")]
struct ProviderPage {
    nav: Nav,
    name: String,
    legal_name: String,
    website_url: String,
    vi_support: String,
    licenses: Vec<LicenseView>,
    products: Vec<ProductView>,
}

struct LicenseView {
    verified: bool,
    regulator: String,
    country: String,
    license_no: String,
    license_type: String,
    verified_at: String,
    source_url: String,
}

struct ProductView {
    corridor: String,
    method_line: String,
    fee_mode: &'static str,
    limits: String,
    cash_info: Option<String>,
}

async fn provider_page(
    State(st): State<AppState>,
    v: Viewer,
    Path(slug): Path<String>,
) -> Response {
    let res = async {
        let p = db::provider(&st.pool, &slug)
            .await?
            .ok_or_else(|| AppError::NotFound("nhà cung cấp".into()))?;
        let licenses = db::licenses(&st.pool, p.id).await?;
        if !licenses.iter().any(|l| l.status == "VERIFIED") {
            return Err(AppError::NotFound("nhà cung cấp".into())); // BR-02
        }
        let products = db::provider_products(&st.pool, p.id).await?;
        Ok::<_, AppError>(ProviderPage {
            nav: v.nav(&st, "compare"),
            name: p.name,
            legal_name: p.legal_name,
            website_url: p.website_url,
            vi_support: p.vi_support,
            licenses: licenses
                .into_iter()
                .map(|l| LicenseView {
                    verified: l.status == "VERIFIED",
                    regulator: l.regulator,
                    country: l.country,
                    license_no: l.license_no,
                    license_type: l.license_type,
                    verified_at: l
                        .verified_at
                        .map(|t| t.with_timezone(&eta::VN_TZ).format("%d/%m/%Y").to_string())
                        .unwrap_or_else(|| "—".into()),
                    source_url: l.source_url,
                })
                .collect(),
            products: products
                .into_iter()
                .map(|x| ProductView {
                    corridor: x.corridor_code.clone(),
                    method_line: format!(
                        "{} → {}",
                        db::parse_enum::<PayInMethod>(&x.pay_in)
                            .map(pay_in_label)
                            .unwrap_or("?"),
                        db::parse_enum::<PayoutMethod>(&x.payout)
                            .map(payout_label)
                            .unwrap_or("?")
                    ),
                    fee_mode: if x.fee_mode == "ON_TOP" {
                        "Phí cộng thêm vào số tiền gửi"
                    } else {
                        "Phí trừ vào số tiền gửi"
                    },
                    limits: match x.limit_max {
                        Some(m) => format!(
                            "{} – {} mỗi lần",
                            insights::format_int_vi(x.limit_min),
                            insights::format_int_vi(m)
                        ),
                        None => format!("Từ {} mỗi lần", insights::format_int_vi(x.limit_min)),
                    },
                    cash_info: (!x.cash_payin_info.is_empty()).then_some(x.cash_payin_info),
                })
                .collect(),
        })
    }
    .await;
    match res {
        Ok(page) => render(&page),
        Err(e) => message(
            v.nav(&st, "compare"),
            e.status(),
            "Không tìm thấy",
            &e.user_message(),
            "/",
        ),
    }
}

#[derive(Template)]
#[template(path = "chart.html")]
struct ChartPage {
    nav: Nav,
    pair: String,
    base: String,
    /// Các cặp có hành lang: (cặp, nhãn, đang chọn).
    pairs: Vec<(String, String, bool)>,
    trend_headline: Option<String>,
    disclaimer: &'static str,
}

async fn chart_page(State(st): State<AppState>, v: Viewer, Path(pair): Path<String>) -> Response {
    let pair = pair.to_uppercase();
    if !pair.chars().all(|c| c.is_ascii_uppercase() || c == '-') || pair.len() != 7 {
        return message(
            v.nav(&st, "chart"),
            StatusCode::NOT_FOUND,
            "Không tìm thấy",
            "Không tìm thấy cặp tiền này.",
            "/bieu-do/JPY-VND",
        );
    }
    let trend = service::trend(&st, &pair, 30, Utc::now())
        .await
        .ok()
        .flatten();
    let pairs = db::corridors(&st.pool)
        .await
        .unwrap_or_default()
        .iter()
        .map(|c| {
            (
                c.pair(),
                format!("{} · {}", country_vi(&c.source_country), c.source_currency),
                c.pair() == pair,
            )
        })
        .collect();
    render(&ChartPage {
        nav: v.nav(&st, "chart"),
        pairs,
        base: pair[..3].to_string(),
        pair,
        trend_headline: trend.map(|t| t.headline_vi),
        disclaimer: insights::DISCLAIMER_VI,
    })
}
