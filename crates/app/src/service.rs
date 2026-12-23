//! Lớp service: dùng chung cho trang HTML và JSON API (SRS §10, Kế hoạch §6).

use crate::db::{self, LoadedProduct};
use crate::dto::*;
use crate::error::{AppError, AppResult};
use crate::fmt;
use crate::state::AppState;
use chrono::{DateTime, Duration, Utc};
use domain::{Currency, RateSource};
use quote_engine::{CompareInput, Mode, Quote};
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::str::FromStr;
use uuid::Uuid;

pub const DISCLAIMER: &str = "Số tiền thực nhận là ước tính theo dữ liệu tại thời điểm cập nhật. Vui lòng kiểm tra lại trên ứng dụng của nhà cung cấp trước khi xác nhận.";

/// Đọc số kiểu Việt Nam: dấu chấm phân cách nghìn, dấu phẩy thập phân. Cũng chấp nhận dạng máy
/// (`1234.5`) khi chỉ có một dấu chấm và phần sau dấu chấm không đúng 3 chữ số.
pub fn parse_vi_decimal(raw: &str) -> Option<Decimal> {
    let s: String = raw
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{202F}')
        .collect();
    if s.is_empty() {
        return None;
    }
    let normalized = if s.contains(',') {
        s.replace('.', "").replace(',', ".")
    } else if s.matches('.').count() == 1 && s.rsplit('.').next().is_some_and(|f| f.len() != 3) {
        s
    } else {
        s.replace('.', "")
    };
    Decimal::from_str(&normalized).ok()
}

pub fn parse_amount(raw: &str, cur: Currency) -> AppResult<Decimal> {
    if raw.trim().is_empty() {
        return Err(AppError::field(
            "amount",
            "REQUIRED",
            "Vui lòng nhập số tiền.",
        ));
    }
    let v = parse_vi_decimal(raw)
        .ok_or_else(|| AppError::field("amount", "FORMAT", "Số tiền không hợp lệ."))?;
    if v <= Decimal::ZERO {
        return Err(AppError::field("amount", "MIN", "Số tiền phải lớn hơn 0."));
    }
    if v > Decimal::from(1_000_000_000) {
        return Err(AppError::field("amount", "MAX", "Số tiền quá lớn."));
    }
    if v.normalize().scale() > cur.minor_units() {
        return Err(AppError::field(
            "amount",
            "SCALE",
            "Số tiền có quá nhiều chữ số thập phân.",
        ));
    }
    Ok(v)
}

fn freshness(
    st: &AppState,
    src: RateSource,
    captured: DateTime<Utc>,
    now: DateTime<Utc>,
) -> (FreshnessStatus, bool) {
    let age = now - captured;
    let fresh_limit = match src {
        RateSource::Manual => Duration::hours(st.config.manual_stale_hours),
        _ => Duration::hours(st.config.api_stale_hours),
    };
    let excluded = age > Duration::hours(st.config.exclude_after_hours);
    (
        if age > fresh_limit {
            FreshnessStatus::Stale
        } else {
            FreshnessStatus::Fresh
        },
        excluded,
    )
}

/// Câu tóm tắt phí ẩn (FR-CAL-006).
fn summary_text(q: &Quote, cur: Currency) -> String {
    if !q.eligible {
        return "Không áp dụng được với số tiền này.".into();
    }
    let Some(c) = &q.cost else {
        return format!(
            "Phí {}. Chưa có tỷ giá tham chiếu để tính phí ẩn.",
            fmt::foreign(q.fee, cur)
        );
    };
    if c.fx_markup_vnd < Decimal::ZERO {
        return format!(
            "Phí {} và tỷ giá tốt hơn thị trường {}. Tổng chi phí ~{}.",
            fmt::foreign(q.fee, cur),
            fmt::pct(-c.markup_pct),
            fmt::vnd(c.total_cost_vnd.max(Decimal::ZERO))
        );
    }
    if q.fee.is_zero() {
        return format!(
            "Phí 0 đ nhưng tỷ giá thấp hơn thị trường {}, thực tế bạn mất {}.",
            fmt::pct(c.markup_pct),
            fmt::approx_vnd(c.total_cost_vnd)
        );
    }
    format!(
        "Phí {} ({}) và tỷ giá thấp hơn thị trường {} ({}). Tổng bạn mất {}.",
        fmt::foreign(q.fee, cur),
        fmt::approx_vnd(c.fee_cost_vnd),
        fmt::pct(c.markup_pct),
        fmt::approx_vnd(c.fx_markup_vnd),
        fmt::approx_vnd(c.total_cost_vnd)
    )
}

/// So sánh các kênh (UC-01, UC-03). Kết quả tính được cache tối đa 60 giây (FR-CAL-007); mỗi lượt gọi
/// vẫn nhận `comparison_id` riêng và được ghi lại khi `record = true`.
pub async fn compare(
    st: &AppState,
    req: &CompareRequest,
    now: DateTime<Utc>,
    record: bool,
) -> AppResult<CompareResponse> {
    let base = match st.compare_cache.get(req, now) {
        Some(hit) => hit,
        None => {
            let version = st.compare_cache.version();
            let fresh = std::sync::Arc::new(compute_compare(st, req, now).await?);
            st.compare_cache.put(version, req, now, fresh.clone());
            fresh
        }
    };
    let mut resp = (*base).clone();
    let comparison_id = Uuid::new_v4();
    resp.comparison_id = comparison_id.to_string();
    for r in &mut resp.results {
        r.click_out_url = format!("/out/{}?cid={}", r.product_id, comparison_id);
    }

    if record {
        let filters = serde_json::to_value(&req.filters).unwrap_or_default();
        let mode_s = db::enum_str(&req.mode);
        if let Err(e) = db::record_comparison(
            &st.pool,
            comparison_id,
            &resp.corridor,
            &mode_s,
            resp.amount,
            &filters,
            req.apply_promos,
        )
        .await
        {
            tracing::warn!(error = %e, "không ghi được lượt so sánh");
        }
    }
    Ok(resp)
}

/// Phần tính toán thuần của so sánh (không ghi CSDL, chưa gán `comparison_id`).
async fn compute_compare(
    st: &AppState,
    req: &CompareRequest,
    now: DateTime<Utc>,
) -> AppResult<CompareResponse> {
    let corridor = db::corridor(&st.pool, &req.corridor)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("hành lang {}", req.corridor)))?;
    let cur = corridor.currency();
    let mode = match req.mode {
        ModeDto::Send => Mode::Send,
        ModeDto::Receive => Mode::Receive,
    };
    let amount = parse_amount(
        &req.amount,
        if mode == Mode::Send {
            cur
        } else {
            Currency::VND
        },
    )?;

    let (products, skipped) = db::load_products(&st.pool, &corridor, now).await?;
    if !skipped.is_empty() {
        tracing::debug!(?skipped, "sản phẩm bị bỏ qua khi so sánh");
    }
    let src_holidays = db::holidays(&st.pool, &corridor.source_country).await?;
    let vn_holidays = db::holidays(&st.pool, "VN").await?;

    // BR-06: loại sản phẩm quá cũ; tính ETA (không phụ thuộc số tiền) rồi lọc theo bộ lọc.
    let total_before = products.len();
    let mut kept: Vec<(LoadedProduct, eta::Eta, FreshnessStatus)> = Vec::new();
    for p in products {
        let (fresh, excluded) =
            freshness(st, p.snapshot.rate_source, p.snapshot.rate_captured_at, now);
        if excluded {
            continue;
        }
        let f = &req.filters;
        if (!f.pay_in.is_empty() && !f.pay_in.contains(&p.snapshot.pay_in))
            || (!f.payout.is_empty() && !f.payout.contains(&p.snapshot.payout))
        {
            continue;
        }
        let e = eta::estimate(now, &p.schedule, &src_holidays, &vn_holidays);
        if !f.speed.is_empty() && !f.speed.contains(&e.speed_class) {
            continue;
        }
        kept.push((p, e, fresh));
    }
    let hidden_count = total_before - kept.len();

    let mid = db::latest_mid(&st.pool, &corridor.pair()).await?;
    let mid_dto = mid.as_ref().map(|m| MidRateDto {
        pair: corridor.pair(),
        rate: m.rate,
        source: m.source.clone(),
        captured_at: m.captured_at,
        stale: now - m.captured_at > Duration::hours(st.config.mid_stale_hours),
    });
    let mid_value = mid_dto.as_ref().filter(|m| !m.stale).map(|m| m.rate); // BR-05

    let snapshots: Vec<_> = kept.iter().map(|(p, _, _)| p.snapshot.clone()).collect();
    let input = CompareInput {
        mode,
        amount,
        apply_promos: req.apply_promos,
    };
    let quotes = quote_engine::compare(&input, &snapshots, mid_value);

    let by_id: HashMap<&str, &(LoadedProduct, eta::Eta, FreshnessStatus)> = kept
        .iter()
        .map(|k| (k.0.snapshot.product_id.as_str(), k))
        .collect();
    let results = quotes
        .iter()
        .filter_map(|q| {
            let (p, e, fresh) = by_id.get(q.product_id.as_str())?;
            Some(QuoteDto {
                rank: q.rank,
                product_id: q.product_id.clone(),
                provider: ProviderSummary {
                    slug: p.snapshot.provider_slug.clone(),
                    name: p.snapshot.provider_name.clone(),
                    licensed: p.licensed,
                    logo_url: p.logo_url.clone(),
                },
                pay_in_method: p.snapshot.pay_in,
                payout_method: p.snapshot.payout,
                eligible: q.eligible,
                ineligible_reason: q.ineligible_reason,
                pay_amount: q.pay_amount,
                converted_amount: q.converted_amount,
                fee: q.fee,
                fee_mode: p.snapshot.fee_mode,
                payout_fee_vnd: q.payout_fee_vnd,
                rate: q.rate,
                receive_amount: q.receive_amount,
                delta_vs_best: q.delta_vs_best,
                cost: q.cost.clone(),
                summary_text: summary_text(q, cur),
                eta: EtaDto {
                    speed_class: e.speed_class,
                    earliest: e.earliest,
                    latest: e.latest,
                    delayed_by_holiday: e.delayed_by_holiday,
                    explanation_code: e.explanation,
                    explanation: e.explanation.message_vi().to_string(),
                },
                freshness: FreshnessDto {
                    status: *fresh,
                    source: p.snapshot.rate_source,
                    captured_at: p.snapshot.rate_captured_at,
                },
                promo: q.promo.clone(),
                under_review: p.under_review,
                cash_payin_info: p.cash_payin_info.clone(),
                notice: p.notice.clone(),
                click_out_url: String::new(), // gán trong `compare`
            })
        })
        .collect::<Vec<_>>();

    let benchmark_receive = mid_value.map(|m| {
        let basis = match mode {
            Mode::Send => amount,
            Mode::Receive => results.first().map(|r| r.pay_amount).unwrap_or(amount),
        };
        Currency::VND.floor(basis * m)
    });

    let bank_reference = db::latest_bank_rate(&st.pool, cur.code(), now - Duration::hours(72))
        .await?
        .map(|b| {
            let bank = match b.bank.as_str() {
                crate::ingest::VCB_BANK => "Vietcombank".to_string(),
                other => other.to_string(),
            };
            BankReferenceDto {
                bank,
                rate_kind: "BUY_TRANSFER".into(),
                rate: b.buy_transfer,
                captured_at: b.captured_at,
                receive_amount: (mode == Mode::Send)
                    .then(|| Currency::VND.floor(amount * b.buy_transfer)),
                pay_amount: (mode == Mode::Receive).then(|| {
                    let scale = Decimal::from(10u64.pow(cur.minor_units()));
                    (amount / b.buy_transfer * scale).ceil() / scale
                }),
            }
        });

    Ok(CompareResponse {
        comparison_id: String::new(), // gán trong `compare`
        corridor: corridor.code.clone(),
        mode: req.mode,
        amount,
        source_currency: cur,
        target_currency: Currency::VND,
        mid_rate: mid_dto,
        benchmark_receive,
        bank_reference,
        hidden_count,
        results,
        disclaimer: DISCLAIMER.into(),
    })
}

/// Lịch sử tỷ giá theo ngày (FR-RATE-003).
pub async fn rate_history(
    st: &AppState,
    pair: &str,
    range: &str,
    now: DateTime<Utc>,
) -> AppResult<RateHistory> {
    let days = match range {
        "7d" => 7,
        "30d" => 30,
        "90d" => 90,
        _ => {
            return Err(AppError::field(
                "range",
                "ENUM",
                "range phải là 7d, 30d hoặc 90d.",
            ))
        }
    };
    let today = now.with_timezone(&eta::VN_TZ).date_naive();
    let rows = db::daily_mid(&st.pool, pair, today, days).await?;
    let points: Vec<HistoryPoint> = rows
        .iter()
        .map(|r| HistoryPoint {
            t: r.day,
            rate: r.rate,
        })
        .collect();
    let stats = if points.is_empty() {
        None
    } else {
        let n = Decimal::from(points.len());
        let avg = (points.iter().map(|p| p.rate).sum::<Decimal>() / n).round_dp(4);
        let current = db::latest_mid(&st.pool, pair)
            .await?
            .map(|m| m.rate)
            .unwrap_or(points[points.len() - 1].rate);
        Some(HistoryStats {
            min: points.iter().map(|p| p.rate).min().unwrap_or_default(),
            max: points.iter().map(|p| p.rate).max().unwrap_or_default(),
            avg,
            current,
            current_vs_avg_pct: ((current - avg) / avg * Decimal::ONE_HUNDRED).round_dp(2),
        })
    };
    Ok(RateHistory {
        pair: pair.to_string(),
        range: range.to_string(),
        interval: "1d".into(),
        stats,
        points,
    })
}

/// Nhãn xu hướng (FR-RATE-005): chuỗi đóng cửa ngày, không gồm hôm nay.
pub async fn trend(
    st: &AppState,
    pair: &str,
    window_days: i64,
    now: DateTime<Utc>,
) -> AppResult<Option<insights::Trend>> {
    let today = now.with_timezone(&eta::VN_TZ).date_naive();
    let yesterday = today.pred_opt().unwrap_or(today);
    let rows = db::daily_mid(&st.pool, pair, yesterday, window_days).await?;
    let Some(current) = db::latest_mid(&st.pool, pair).await? else {
        return Ok(None);
    };
    let series: Vec<Decimal> = rows.iter().map(|r| r.rate).collect();
    let min_points = usize::try_from(window_days * 2 / 3).unwrap_or(20);
    Ok(insights::trend(&series, current.rate, min_points))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn parses_vietnamese_amounts() {
        assert_eq!(
            parse_amount("100.000", Currency::JPY).unwrap(),
            dec!(100000)
        );
        assert_eq!(parse_amount("100000", Currency::JPY).unwrap(), dec!(100000));
        assert_eq!(
            parse_amount("1.234,50", Currency::USD).unwrap(),
            dec!(1234.50)
        );
        assert_eq!(parse_amount("1234.5", Currency::USD).unwrap(), dec!(1234.5));
        assert_eq!(
            parse_amount(" 17.000.000 ", Currency::VND).unwrap(),
            dec!(17000000)
        );
        assert!(parse_amount("0", Currency::JPY).is_err());
        assert!(parse_amount("abc", Currency::JPY).is_err());
        assert!(parse_amount("100,5", Currency::JPY).is_err());
    }
}
