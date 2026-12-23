//! Thu thập tỷ giá và biểu phí dạng chữ trong HTML từ trang công khai của nhà cung cấp (FR-ING-006).
//!
//! Chỉ dùng các hãng đã kiểm tra điều khoản sử dụng và `robots.txt` (22/12/2026):
//! - **DCOM** (株式会社ディコミュニケーションズ, 北陸財務局長 第00001号): `robots.txt` cho phép tất cả,
//!   không có điều khoản cấm thu thập/sao chép; tỷ giá và phí là chữ trong HTML.
//! - **Brastel Remit** (ブラステル株式会社, 関東財務局長 第00016号): không có `robots.txt`, điều khoản
//!   không cấm; tỷ giá và phí là chữ trong HTML.
//!
//! Quy tắc lịch sự: tự giới thiệu bằng User-Agent `WischeckBot`, kiểm tra `robots.txt` mỗi lượt,
//! tối thiểu 10 giây giữa hai request tới cùng một tên miền, chạy tối đa 1 lần/giờ, tránh giờ bảo
//! trì đã công bố. Chỉ lưu con số (tỷ giá, thời điểm cập nhật, bậc phí), không sao chép nội dung.
//! Tỷ giá lệch quá 5% so với tỷ giá thị trường được đưa vào trạng thái chờ duyệt.

use crate::ingest::{publish, sync_promo, upsert_product, AutoPromo, ProviderSpec};
use crate::state::AppState;
use anyhow::Context;
use chrono::{DateTime, Datelike, NaiveDateTime, NaiveTime, TimeZone, Timelike, Utc, Weekday};
use chrono_tz::Asia::Tokyo;
use domain::FeeTier;
use rust_decimal::Decimal;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use uuid::Uuid;

pub const USER_AGENT: &str = "WischeckBot/0.3 (+https://wischeck.tech/phuong-phap)";
const MIN_GAP: Duration = Duration::from_secs(10);
/// Lệch tối đa so với tỷ giá thị trường trước khi phải duyệt tay.
const MAX_DEVIATION_PCT: i64 = 5;

// ---------------------------------------------------------------------------
// Phần thuần (có test)
// ---------------------------------------------------------------------------

/// Một nhóm trong `robots.txt`: danh sách User-agent và các quy tắc `(allow?, mẫu đường dẫn)`.
type RobotsGroup = (Vec<String>, Vec<(bool, String)>);

/// `robots.txt`: path có được phép cho `agent` không (nhóm khớp tên trước, nếu không thì `*`;
/// quy tắc dài nhất thắng; `Allow` thắng khi dài bằng nhau).
pub fn robots_allowed(robots: &str, agent: &str, path: &str) -> bool {
    let agent = agent.to_ascii_lowercase();
    let mut groups: Vec<RobotsGroup> = Vec::new();
    let mut last_was_agent = false;
    for raw in robots.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let (k, v) = (k.trim().to_ascii_lowercase(), v.trim().to_string());
        match k.as_str() {
            "user-agent" => {
                if !last_was_agent || groups.is_empty() {
                    groups.push((Vec::new(), Vec::new()));
                }
                if let Some(g) = groups.last_mut() {
                    g.0.push(v.to_ascii_lowercase());
                }
                last_was_agent = true;
            }
            "allow" | "disallow" => {
                last_was_agent = false;
                if let Some(g) = groups.last_mut() {
                    if !v.is_empty() {
                        g.1.push((k == "allow", v));
                    }
                }
            }
            _ => last_was_agent = false,
        }
    }
    let pick = |want: &dyn Fn(&str) -> bool| {
        groups
            .iter()
            .filter(|(agents, _)| agents.iter().any(|a| want(a)))
            .flat_map(|(_, rules)| rules.iter().cloned())
            .collect::<Vec<_>>()
    };
    let mut rules = pick(&|a: &str| a != "*" && agent.contains(a));
    if rules.is_empty() {
        rules = pick(&|a: &str| a == "*");
    }
    let matches = |pat: &str| {
        let pat = pat.trim_end_matches('$');
        match pat.split_once('*') {
            None => path.starts_with(pat),
            Some((pre, post)) => path.starts_with(pre) && path[pre.len()..].contains(post),
        }
    };
    rules
        .iter()
        .filter(|(_, p)| matches(p))
        .max_by_key(|(allow, p)| (p.len(), *allow))
        .is_none_or(|(allow, _)| *allow)
}

/// Các đoạn chữ giữa các thẻ HTML (đã gộp khoảng trắng, bỏ đoạn rỗng).
pub fn text_tokens(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut in_tag = false;
    let flush = |buf: &mut String, out: &mut Vec<String>| {
        let t = buf
            .replace("&nbsp;", " ")
            .replace("&amp;", "&")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !t.is_empty() {
            out.push(t);
        }
        buf.clear();
    };
    for c in html.chars() {
        match c {
            '<' => {
                flush(&mut buf, &mut out);
                in_tag = true;
            }
            '>' if in_tag => in_tag = false,
            _ if !in_tag => buf.push(c),
            _ => {}
        }
    }
    flush(&mut buf, &mut out);
    out
}

/// Các số trong một chuỗi (bỏ dấu phẩy ngăn cách nghìn): `"¥1,000 to ¥30,000"` → `[1000, 30000]`.
pub fn numbers(s: &str) -> Vec<Decimal> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars().chain(std::iter::once(' ')) {
        if c.is_ascii_digit() || (c == '.' && !cur.is_empty()) || (c == ',' && !cur.is_empty()) {
            cur.push(c);
        } else if !cur.is_empty() {
            let clean = cur.trim_end_matches(['.', ',']).replace(',', "");
            if let Ok(d) = Decimal::from_str(&clean) {
                out.push(d);
            }
            cur.clear();
        }
    }
    out
}

/// Một bậc phí đọc từ bảng: số tiền chuyển trong `[min, max]` (gồm hai đầu), phí cố định.
#[derive(Debug, Clone, PartialEq)]
pub struct FeeBand {
    pub min: Decimal,
    pub max: Decimal,
    pub fee: Decimal,
}

/// Đọc các cặp "khoảng số tiền" → "¥ phí" liên tiếp trong danh sách đoạn chữ.
pub fn fee_bands(tokens: &[String]) -> Vec<FeeBand> {
    let mut out = Vec::new();
    let mut pending: Option<(Decimal, Decimal)> = None;
    // Ký hiệu "¥" có thể nằm trong thẻ riêng, tách khỏi con số (`<span>¥</span>390`).
    let mut yen = false;
    for t in tokens {
        let t = t.trim();
        let n = numbers(t);
        let is_range = n.len() == 2 && (t.contains(" - ") || t.contains(" to ")) && n[0] < n[1];
        if is_range {
            pending = Some((n[0], n[1]));
            yen = false;
            continue;
        }
        let Some((min, max)) = pending else {
            continue;
        };
        let fee = match (t.starts_with('¥'), n.len()) {
            (true, 1) => Some(n[0]),
            (true, 0) => {
                yen = true;
                None
            }
            (false, 1) if yen && t.chars().all(|c| c.is_ascii_digit() || c == ',') => Some(n[0]),
            _ => None,
        };
        if let Some(fee) = fee {
            out.push(FeeBand { min, max, fee });
            pending = None;
            yen = false;
        }
    }
    out
}

/// Bậc phí → biểu phí cố định theo khoảng, kèm hạn mức `(min, max)`.
pub fn bands_to_tiers(bands: &[FeeBand]) -> Option<(Vec<FeeTier>, Decimal, Decimal)> {
    let mut b = bands.to_vec();
    b.sort_by_key(|x| x.min);
    let (first, last) = (b.first()?.min, b.last()?.max);
    let tiers = b
        .iter()
        .enumerate()
        .map(|(i, x)| FeeTier {
            min_amount: x.min,
            max_amount: (i + 1 < b.len()).then(|| x.max + Decimal::ONE),
            fixed: x.fee,
            pct: Decimal::ZERO,
            min_fee: None,
            max_fee: None,
        })
        .collect();
    Some((tiers, first, last))
}

fn jst(s: &str, fmt: &str) -> Option<DateTime<Utc>> {
    let n = NaiveDateTime::parse_from_str(s.trim(), fmt).ok()?;
    Tokyo
        .from_local_datetime(&n)
        .single()
        .map(|t| t.with_timezone(&Utc))
}

/// Tỷ giá đọc được từ trang: số VND cho 1 JPY và thời điểm hãng ghi là cập nhật.
#[derive(Debug, Clone, PartialEq)]
pub struct PageRate {
    pub rate: Decimal,
    pub updated_at: Option<DateTime<Utc>>,
}

/// DCOM `/vi/fx-rate`: ô `VND 161.0000` sau dòng "Viet Nam Dong (VND)"; "Cập nhật lúc: 2026-12-22 12:02" (JST).
pub fn parse_dcom_rate(html: &str) -> Option<PageRate> {
    let after = &html[html.find("Viet Nam Dong (VND)")?..];
    let rate = text_tokens(&after[..after.len().min(3000)])
        .iter()
        .find(|t| t.starts_with("VND "))
        .and_then(|t| numbers(t).first().copied())?;
    let updated_at = html
        .split_once("Cập nhật lúc:")
        .and_then(|(_, r)| r.split('<').next())
        .and_then(|s| jst(s, "%Y-%m-%d %H:%M"));
    Some(PageRate { rate, updated_at })
}

/// DCOM `/vi/fee-rate`: bảng dưới tiêu đề "CHUYỂN ĐẾN VIỆT NAM…".
pub fn parse_dcom_fees(html: &str) -> Vec<FeeBand> {
    let Some(i) = html.find("CHUYỂN ĐẾN VIỆT NAM") else {
        return vec![];
    };
    let rest = &html[i..];
    let end = rest.find("</table>").unwrap_or(rest.len());
    fee_bands(&text_tokens(&rest[..end]))
}

/// DCOM `/vi/fee-rate`, bảng "PHÍ NẠP VÀ RÚT TIỀN BẰNG THẺ DCOM": (phí nạp mỗi lần, tối đa mỗi lần)
/// tại ATM Seven Bank, cột cuối của hàng "Nạp tiền" đầu tiên (thẻ vàng).
pub fn parse_dcom_atm(html: &str) -> Option<(Decimal, Decimal)> {
    let table = &html[html.find("PHÍ NẠP VÀ RÚT TIỀN BẰNG THẺ DCOM")?..];
    let tokens = text_tokens(table);
    let start = tokens.iter().position(|t| t == "Nạp tiền")? + 1;
    let row: Vec<&String> = tokens[start..]
        .iter()
        .take_while(|t| *t != "Rút tiền")
        .collect();
    let [.., fee, limit] = row.as_slice() else {
        return None;
    };
    let fee = fee.starts_with('¥').then(|| numbers(fee))?;
    let limit = *numbers(limit).first()?;
    (fee.len() == 1 && limit >= Decimal::from(10_000)).then(|| (fee[0], limit))
}

/// Bậc phí khi nộp tiền mặt: cộng phí nạp, và một lần nạp phải đủ cho cả tiền chuyển lẫn phí.
pub fn with_deposit_fee(bands: &[FeeBand], deposit: Decimal, limit: Decimal) -> Vec<FeeBand> {
    bands
        .iter()
        .map(|b| FeeBand {
            min: b.min,
            max: b.max.min(limit - b.fee),
            fee: b.fee + deposit,
        })
        .filter(|b| b.min < b.max)
        .collect()
}

/// Brastel `/eng/rates`: dòng `data-marker="all-V1"` (Vietnam, gửi vào tài khoản ngân hàng),
/// ô `col-xchg-rate` "160.80 VND"; "Last update : 2026/12/22 23:19" (JST).
pub fn parse_brastel_rate(html: &str) -> Option<PageRate> {
    let row = &html[html.find("data-marker=\"all-V1\"")?..];
    let row = &row[..row.find("</tr>")?];
    let cell = &row[row.find("col-xchg-rate")?..];
    let rate = text_tokens(cell)
        .iter()
        .find(|t| t.ends_with("VND"))
        .and_then(|t| numbers(t).first().copied())?;
    let updated_at = html.split_once("last-update\">").and_then(|(_, r)| {
        let span = r.split("</span>").next()?;
        let text = text_tokens(span).join(" ");
        jst(text.split_once(':')?.1, "%Y/%m/%d %H:%M")
    });
    Some(PageRate { rate, updated_at })
}

/// Brastel `/eng/fees`: khối `country-V1` ("From ¥1,000 to ¥30,000" → "¥ 390").
pub fn parse_brastel_fees(html: &str) -> Vec<FeeBand> {
    let Some(i) = html.find("transfer-fees-container country-V1") else {
        return vec![];
    };
    let rest = &html[i..];
    let end = rest.find("</table>").unwrap_or(rest.len().min(6000));
    fee_bands(&text_tokens(&rest[..end]))
}

/// Báo giá E9pay từ `/cmm/calcExchangeRate.do` (JSON có trường `data` là chuỗi JSON lồng).
#[derive(Debug, Clone, PartialEq)]
pub struct E9payQuote {
    pub rate: PageRate,
    /// Số KRW cho 1 USD mà E9pay áp dụng (dùng để đổi hạn mức USD sang KRW).
    pub krw_per_usd: Decimal,
}

/// Tỷ giá VND/KRW = số VND nhận / (số KRW gửi − phí trong mô phỏng); thời điểm theo giờ Seoul.
pub fn parse_e9pay_quote(body: &str) -> Option<E9payQuote> {
    let outer: serde_json::Value = serde_json::from_str(body).ok()?;
    let d: serde_json::Value = serde_json::from_str(outer["data"].as_str()?).ok()?;
    if d["RESULT_COD"].as_str() != Some("S") {
        return None;
    }
    let num = |k: &str| {
        d[k].as_str()
            .and_then(|s| Decimal::from_str(&s.replace(',', "")).ok())
    };
    let sent = num("DEFRAY_AMOUNT")? - num("REMIT_FEE").unwrap_or_default();
    let received = num("LAST_RECPTN_AMOUNT").or_else(|| num("RCVER_EXPECT_RECPT_AMOUNT"))?;
    if sent <= Decimal::ZERO || received <= Decimal::ZERO {
        return None;
    }
    let updated_at = match (d["APPLC_EHGT_DT"].as_str(), d["APPLC_EHGT_TIME"].as_str()) {
        (Some(dt), Some(tm)) => {
            NaiveDateTime::parse_from_str(&format!("{dt}{tm:0>6}"), "%Y%m%d%H%M%S")
                .ok()
                .and_then(|n| chrono_tz::Asia::Seoul.from_local_datetime(&n).single())
                .map(|t| t.with_timezone(&Utc))
        }
        _ => None,
    };
    Some(E9payQuote {
        rate: PageRate {
            rate: (received / sent).round_dp(6),
            updated_at,
        },
        krw_per_usd: num("APPLC_EHGT")?,
    })
}

/// Câu mở đầu từng cách nhận tiền ở Việt Nam trên trang E9pay.
const E9PAY_ACCOUNT: &str = "베트남 계좌로";
const E9PAY_CASH: &str = "베트남 현지 은행에 직접";

/// E9pay `/service/outbound`: khối của một cách nhận tiền ở Việt Nam (tìm theo câu mở đầu `method`)
/// → (phí mỗi giao dịch KRW, hạn mức mỗi lần USD).
pub fn parse_e9pay_fee(html: &str, method: &str) -> Option<(Decimal, Decimal)> {
    let i = html.find(method)?;
    let rest = &html[i..];
    let end = rest.find("</dl>").unwrap_or(rest.len().min(4000));
    let tokens = text_tokens(&rest[..end]);
    let after = |label: &str| {
        tokens
            .iter()
            .position(|t| t.contains(label))
            .and_then(|p| tokens.get(p + 1))
            .and_then(|t| numbers(t).first().copied())
    };
    Some((after("건당 수수료")?, after("1회 송금 한도")?))
}

/// Trang Cross `/ko/remittance/vietnam` (chữ trong HTML do Next.js dựng sẵn).
#[derive(Debug, Clone, PartialEq)]
pub struct CrossPage {
    pub rate: PageRate,
    /// Phí mỗi giao dịch (KRW).
    pub fee: Decimal,
    /// Trang ghi "첫 송금은 수수료 면제" (miễn phí lần chuyển đầu tiên).
    pub first_free: bool,
    /// Số VND nhận tối thiểu / tối đa mỗi lần.
    pub min_vnd: Option<Decimal>,
    pub max_vnd: Option<Decimal>,
}

/// "100 VND = 5.1681원" → 19,349… VND/KRW; "2026-12-23 22:08 KST 기준"; "건당 5,000원";
/// "200,000 VND ~ 100,000,000 VND".
pub fn parse_cross(html: &str) -> Option<CrossPage> {
    let tokens = text_tokens(html);
    let rate = tokens.iter().find_map(|t| {
        let (lhs, rhs) = t.split_once("VND =")?;
        let vnd = *numbers(lhs).last()?;
        let krw = *numbers(rhs.split('원').next()?).first()?;
        (krw > Decimal::ZERO && rhs.contains('원')).then(|| (vnd / krw).round_dp(6))
    })?;
    let updated_at = tokens.iter().find_map(|t| {
        let i = t.find("KST 기준")?;
        let head = t[..i].trim_end();
        let start = head.len().checked_sub(16)?;
        jst_like(&head[start..], chrono_tz::Asia::Seoul)
    });
    let fee_text = tokens
        .iter()
        .find(|t| t.starts_with("건당") && t.contains('원'))?;
    let fee = numbers(fee_text).first().copied()?;
    let range = tokens
        .iter()
        .find(|t| t.contains("VND ~") && numbers(t).len() == 2)
        .map(|t| numbers(t));
    Some(CrossPage {
        rate: PageRate { rate, updated_at },
        fee,
        first_free: fee_text.contains("첫 송금") && fee_text.contains("면제"),
        min_vnd: range.as_ref().map(|r| r[0]),
        max_vnd: range.as_ref().map(|r| r[1]),
    })
}

fn jst_like(s: &str, tz: chrono_tz::Tz) -> Option<DateTime<Utc>> {
    let n = NaiveDateTime::parse_from_str(s.trim(), "%Y-%m-%d %H:%M").ok()?;
    tz.from_local_datetime(&n)
        .single()
        .map(|t| t.with_timezone(&Utc))
}

/// Giờ bảo trì Brastel đã công bố: 04:20–05:00 hằng ngày, thứ Ba 21:00 → 06:00 thứ Tư (JST).
pub fn brastel_maintenance(now: DateTime<Utc>) -> bool {
    let t = now.with_timezone(&Tokyo);
    let hm = t.hour() * 60 + t.minute();
    (260..300).contains(&hm)
        || (t.weekday() == Weekday::Tue && hm >= 21 * 60)
        || (t.weekday() == Weekday::Wed && hm < 6 * 60)
}

/// Tỷ giá lệch quá `MAX_DEVIATION_PCT`% so với tỷ giá thị trường thì phải duyệt tay.
pub fn needs_review(rate: Decimal, mid: Option<Decimal>) -> bool {
    match mid {
        Some(m) if m > Decimal::ZERO => {
            ((rate - m).abs() / m) * Decimal::ONE_HUNDRED > Decimal::from(MAX_DEVIATION_PCT)
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// Mạng + ghi CSDL
// ---------------------------------------------------------------------------

/// Phiên xem trang: cookie nhận từ trang vào và địa chỉ trang vừa mở.
struct Session {
    cookie: String,
    referer: String,
}

/// Header `Cookie` từ các `Set-Cookie`: chỉ giữ `tên=giá trị`, bỏ thuộc tính (path, HttpOnly…).
pub fn cookie_header<'a>(set_cookie: impl Iterator<Item = &'a str>) -> String {
    set_cookie
        .filter_map(|c| c.split(';').next())
        .map(str::trim)
        .filter(|c| c.contains('='))
        .collect::<Vec<_>>()
        .join("; ")
}

/// Hãng trả 403 (từ chối truy cập).
fn is_forbidden(e: &anyhow::Error) -> bool {
    e.downcast_ref::<reqwest::Error>()
        .and_then(|e| e.status())
        .is_some_and(|s| s == reqwest::StatusCode::FORBIDDEN)
}

struct Fetcher<'a> {
    http: &'a reqwest::Client,
    last: Option<std::time::Instant>,
    session: Option<Session>,
}

impl<'a> Fetcher<'a> {
    fn new(http: &'a reqwest::Client) -> Self {
        Fetcher {
            http,
            last: None,
            session: None,
        }
    }

    async fn get(&mut self, url: &str) -> anyhow::Result<reqwest::Response> {
        if let Some(t) = self.last {
            let wait = MIN_GAP.saturating_sub(t.elapsed());
            tokio::time::sleep(wait).await;
        }
        self.last = Some(std::time::Instant::now());
        let mut req = self
            .http
            .get(url)
            .header(reqwest::header::USER_AGENT, USER_AGENT);
        if let Some(s) = &self.session {
            req = req.header(reqwest::header::REFERER, s.referer.as_str());
            if !s.cookie.is_empty() {
                req = req.header(reqwest::header::COOKIE, s.cookie.as_str());
            }
        }
        Ok(req.send().await?)
    }

    fn allowed(path: &str, robots: &Option<String>) -> anyhow::Result<()> {
        if let Some(rb) = robots {
            anyhow::ensure!(
                robots_allowed(rb, USER_AGENT, path),
                "robots.txt không cho phép {path}"
            );
        }
        Ok(())
    }

    /// Vào từ trang chủ như người xem: giữ cookie phiên, các trang sau ghi đúng trang vừa mở.
    /// Dùng cho trang không cho mở thẳng trang con. Vẫn tự giới thiệu là `WischeckBot`.
    async fn enter(
        &mut self,
        base: &str,
        path: &str,
        robots: &Option<String>,
    ) -> anyhow::Result<()> {
        Self::allowed(path, robots)?;
        let url = format!("{base}{path}");
        let r = self.get(&url).await?.error_for_status()?;
        let cookies = r.headers().get_all(reqwest::header::SET_COOKIE);
        let cookie = cookie_header(cookies.iter().filter_map(|v| v.to_str().ok()));
        self.session = Some(Session {
            cookie,
            referer: url,
        });
        Ok(())
    }

    /// Đọc `robots.txt`; không có file thật (404, hoặc trả HTML) thì coi như cho phép.
    async fn robots(&mut self, base: &str) -> anyhow::Result<Option<String>> {
        let r = self.get(&format!("{base}/robots.txt")).await?;
        let is_text = r
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with("text/plain"));
        if r.status().is_success() && is_text {
            Ok(Some(r.text().await?))
        } else {
            Ok(None)
        }
    }

    async fn page(
        &mut self,
        base: &str,
        path: &str,
        robots: &Option<String>,
    ) -> anyhow::Result<String> {
        Self::allowed(path, robots)?;
        let url = format!("{base}{path}");
        let body = self.get(&url).await?.error_for_status()?.text().await?;
        if let Some(s) = &mut self.session {
            s.referer = url;
        }
        Ok(body)
    }
}

#[allow(clippy::too_many_arguments)]
fn schedule(
    tz: chrono_tz::Tz,
    cutoff: Option<NaiveTime>,
    weekend: bool,
    p50: i64,
    p90: i64,
    payout_open: (u32, u32),
    payout_close: (u32, u32),
) -> serde_json::Value {
    let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).expect("time");
    serde_json::to_value(eta::ProductSchedule {
        source_tz: tz,
        cutoff_local: cutoff,
        processing_start_local: t(9, 0),
        operates_weekend_source: weekend,
        operates_weekend_payout: weekend,
        payout_open_vn: t(payout_open.0, payout_open.1),
        payout_close_vn: t(payout_close.0, payout_close.1),
        processing_minutes_p50: p50,
        processing_minutes_p90: p90,
    })
    .expect("schedule json")
}

const DCOM: ProviderSpec = ProviderSpec {
    corridor: crate::ingest::CORRIDOR,
    country: "JP",
    slug: "dcom",
    name: "DCOM",
    legal_name: "D. Communications, Inc. (株式会社ディコミュニケーションズ)",
    website: "https://sendmoney.co.jp/vi",
    regulator: "Hokuriku Local Finance Bureau (北陸財務局)",
    license_no: "北陸財務局長 第00001号",
    license_source: "https://sendmoney.co.jp/jp/about-us",
    pay_in: "BANK_TRANSFER",
    payout: "VN_BANK_ACCOUNT",
    // 海外送金取引規約: 送金資金 = số tiền chuyển + phí.
    fee_mode: "ON_TOP",
    product_url: "https://sendmoney.co.jp/vi/fx-rate",
    logo: "/static/img/providers/dcom.png",
    notice: "",
    cash_info: "",
};

const E9PAY: ProviderSpec = ProviderSpec {
    corridor: "KR-VN-KRW-VND",
    country: "KR",
    slug: "e9pay",
    name: "E9pay",
    legal_name: "E9pay Co., Ltd. (주식회사 이나인페이)",
    website: "https://www.e9pay.co.kr/",
    regulator: "Ministry of Economy and Finance (기획재정부), giám sát bởi FSS",
    // Trang chủ: "대한민국 기획재정부 1호 소액해외송금 서비스 라이센스" (FAQ: giấy phép số 1, 8/2017).
    license_no: "기획재정부 소액해외송금업 1호 (2017)",
    license_source: "https://www.e9pay.co.kr/cs/faq",
    pay_in: "BANK_TRANSFER",
    payout: "VN_BANK_ACCOUNT",
    // 소액해외송금서비스 이용약관 제7조①: phí được trừ khỏi số tiền nạp trước khi đổi ngoại tệ.
    fee_mode: "DEDUCTED",
    product_url: "https://www.e9pay.co.kr/service/outbound",
    logo: "/static/img/providers/e9pay.png",
    notice: "",
    cash_info: "",
};

const CROSS: ProviderSpec = ProviderSpec {
    corridor: "KR-VN-KRW-VND",
    country: "KR",
    slug: "cross",
    name: "Cross",
    legal_name: "CROSS ENF Inc. ((주)크로스이엔에프)",
    website: "https://www.crossenf.com/",
    regulator: "Ministry of Economy and Finance (기획재정부), giám sát bởi FSS",
    // Chân trang crossenf.com: "소액해외송금서비스업 등록번호 2020-2".
    license_no: "소액해외송금업 등록번호 2020-2",
    license_source: "https://www.crossenf.com/ko/remittance/vietnam",
    pay_in: "BANK_TRANSFER",
    payout: "VN_BANK_ACCOUNT",
    // 서비스이용약관 제8조: "수수료를 차감한 금액을 외화로 환전하여" (phí trừ vào tiền nạp).
    fee_mode: "DEDUCTED",
    product_url: "https://www.crossenf.com/ko/remittance/vietnam",
    logo: "/static/img/providers/cross.png",
    notice: "",
    cash_info: "",
};

const BRASTEL: ProviderSpec = ProviderSpec {
    corridor: crate::ingest::CORRIDOR,
    country: "JP",
    slug: "brastel",
    name: "Brastel Remit",
    legal_name: "Brastel Co., Ltd. (ブラステル株式会社)",
    website: "https://www.brastelremit.jp/eng/home",
    regulator: "Kanto Local Finance Bureau (関東財務局)",
    license_no: "関東財務局長 第00016号",
    license_source: "https://www.brastelremit.jp/eng/home",
    pay_in: "BANK_TRANSFER",
    payout: "VN_BANK_ACCOUNT",
    // Điều 21.9 / 28.2: tiền nộp = số tiền chuyển + phí chuyển.
    fee_mode: "ON_TOP",
    product_url: "https://www.brastelremit.jp/eng/rates",
    logo: "/static/img/providers/brastel.png",
    notice: "",
    cash_info: "",
};

/// Ghi một cách chuyển của hãng: hạn mức và biểu phí từ bảng phí, tỷ giá từ trang tỷ giá.
/// Trả về id sản phẩm và có tỷ giá mới hay không.
async fn save(
    st: &AppState,
    spec: &ProviderSpec,
    sched: serde_json::Value,
    rate: PageRate,
    bands: &[FeeBand],
) -> anyhow::Result<(Uuid, bool)> {
    let (tiers, min, max) = bands_to_tiers(bands).context("không đọc được bảng phí")?;
    // Cặp tiền của hành lang: "KR-VN-KRW-VND" → "KRW-VND".
    let pair = spec.corridor.splitn(3, '-').nth(2).unwrap_or("JPY-VND");
    let mid = crate::db::latest_mid(&st.pool, pair).await?.map(|m| m.rate);
    let review = needs_review(rate.rate, mid);
    if review {
        tracing::warn!(slug = spec.slug, rate = %rate.rate, ?mid, "tỷ giá lệch nhiều so với thị trường, chờ duyệt");
    }
    let now = Utc::now();
    // Thời điểm hãng ghi trên trang; không có hoặc lệch tương lai thì dùng thời điểm đọc.
    let captured_at = rate
        .updated_at
        .filter(|t| *t <= now + chrono::Duration::minutes(10))
        .unwrap_or(now);
    let product_id = upsert_product(&st.pool, spec, &sched, min, Some(max)).await?;
    let new = publish(
        &st.pool,
        product_id,
        &tiers,
        rate.rate,
        captured_at,
        "SCRAPE",
        &format!("scrape:{}", spec.slug),
        review,
    )
    .await?;
    if new && !review {
        st.compare_cache.bump();
    }
    Ok((product_id, new))
}

/// Tỷ giá gần nhất đã đọc của hãng, giữ nguyên thời điểm hãng công bố (nhãn độ tươi vẫn đúng).
async fn last_rate(st: &AppState, slug: &str) -> anyhow::Result<Option<PageRate>> {
    let row: Option<(Decimal, DateTime<Utc>)> = sqlx::query_as(
        "select r.rate, r.captured_at from provider_rates r
         join products p on p.id = r.product_id join providers pv on pv.id = p.provider_id
         where pv.slug = $1 and r.source = 'SCRAPE' and r.status = 'PUBLISHED'
         order by r.captured_at desc limit 1",
    )
    .bind(slug)
    .fetch_optional(&st.pool)
    .await?;
    Ok(row.map(|(rate, at)| PageRate {
        rate,
        updated_at: Some(at),
    }))
}

pub async fn scrape_dcom(st: &AppState) -> anyhow::Result<bool> {
    let base = "https://sendmoney.co.jp";
    let mut f = Fetcher::new(&st.http);
    let robots = f.robots(base).await?;
    // Trang tỷ giá của DCOM có lúc lỗi máy chủ (500): dùng lại tỷ giá gần nhất họ đã công bố.
    let rate = match f.page(base, "/vi/fx-rate", &robots).await {
        Ok(html) => parse_dcom_rate(&html).context("dcom: không thấy tỷ giá VND")?,
        Err(e) => {
            let last = last_rate(st, DCOM.slug).await?;
            tracing::warn!(error = %e, "dcom: trang tỷ giá lỗi, dùng tỷ giá gần nhất");
            last.ok_or(e)?
        }
    };
    let html = f.page(base, "/vi/fee-rate", &robots).await?;
    let bands = parse_dcom_fees(&html);
    // Chuyển khoản tức thì vào tài khoản ngân hàng VN (theo giới thiệu của hãng); ước tính thận trọng.
    let account = schedule(Tokyo, None, true, 30, 120, (0, 0), (23, 59));
    // Nhận tiền mặt tại quầy: cùng bảng phí ("nhận bằng Căn cước công dân"), theo giờ ngân hàng VN.
    let counter = schedule(Tokyo, None, false, 30, 120, (8, 0), (17, 0));
    let mut new = false;
    for (payout, sched) in [("VN_BANK_ACCOUNT", account), ("CASH_PICKUP", counter)] {
        let spec = ProviderSpec { payout, ..DCOM };
        let (_, added) = save(st, &spec, sched.clone(), rate.clone(), &bands).await?;
        new |= added;
        if let Some((deposit, limit)) = parse_dcom_atm(&html) {
            let spec = ProviderSpec {
                pay_in: "ATM_CASH",
                cash_info: DCOM_ATM_INFO,
                ..spec
            };
            let bands = with_deposit_fee(&bands, deposit, limit);
            let (_, added) = save(st, &spec, sched, rate.clone(), &bands).await?;
            new |= added;
        }
    }
    Ok(new)
}

const DCOM_ATM_INFO: &str = "Nạp tiền mặt bằng thẻ DCOM tại ATM Seven Bank hoặc ATM Lawson. Phí nạp mỗi lần đã cộng vào phí trên thẻ. ATM Ngân hàng Bưu điện (Yucho) thu phí nạp cao hơn.";

/// Bật khi Brastel trả 403 dù đã đi từ trang chủ: coi là từ chối, không gọi nữa tới khi khởi động lại.
static BRASTEL_REFUSED: AtomicBool = AtomicBool::new(false);

pub async fn scrape_brastel(st: &AppState) -> anyhow::Result<bool> {
    anyhow::ensure!(
        !brastel_maintenance(Utc::now()),
        "brastel: đang giờ bảo trì, bỏ qua"
    );
    anyhow::ensure!(
        !BRASTEL_REFUSED.load(Ordering::Relaxed),
        "brastel: hãng đã từ chối (403), không gọi nữa"
    );
    let (rate, bands) = match brastel_pages(st).await {
        Err(e) if is_forbidden(&e) => {
            BRASTEL_REFUSED.store(true, Ordering::Relaxed);
            return Err(e);
        }
        pages => pages?,
    };
    // Hãng không công bố thời gian cụ thể: ước tính thận trọng theo ngày làm việc.
    let sched = schedule(
        Tokyo,
        Some(NaiveTime::from_hms_opt(15, 0, 0).expect("time")),
        false,
        180,
        1440,
        (8, 0),
        (17, 0),
    );
    let (_, new) = save(st, &BRASTEL, sched, rate, &bands).await?;
    Ok(new)
}

/// Mở thẳng `/eng/rates` bị trả 403 (từ 23/12/2026), nên đi từ `/home` như người xem bình thường.
async fn brastel_pages(st: &AppState) -> anyhow::Result<(PageRate, Vec<FeeBand>)> {
    let base = "https://www.brastelremit.jp";
    let mut f = Fetcher::new(&st.http);
    let robots = f.robots(base).await?;
    f.enter(base, "/home", &robots).await?;
    let rate = parse_brastel_rate(&f.page(base, "/eng/rates", &robots).await?)
        .context("brastel: không thấy tỷ giá VND")?;
    let bands = parse_brastel_fees(&f.page(base, "/eng/fees", &robots).await?);
    Ok((rate, bands))
}

pub async fn scrape_e9pay(st: &AppState) -> anyhow::Result<bool> {
    let base = "https://www.e9pay.co.kr";
    let mut f = Fetcher::new(&st.http);
    let robots = f.robots(base).await?;
    // Endpoint mà chính trang chủ gọi để hiển thị tỷ giá; GET thường trả JSON (đã kiểm tra 23/12/2026).
    let calc = "/cmm/calcExchangeRate.do?DEFRAY_AMOUNT=1000000&SEND_NATN_COD=KR&CRNCY_COD=KRW&RCVER_EXPECT_NATN_COD=VN03&RCVER_EXPECT_CRNCY_COD=VND&SIMULATION_YN=Y&OVSE_FEE_PROMOTION_YN=N";
    let quote = parse_e9pay_quote(&f.page(base, calc, &robots).await?)
        .context("e9pay: không đọc được báo giá VND")?;
    let html = f.page(base, "/service/outbound", &robots).await?;
    let seoul = chrono_tz::Asia::Seoul;
    // Hãng ghi "24시간 365일", không công bố thời gian về Việt Nam: ước tính thận trọng.
    let account = schedule(seoul, None, true, 30, 120, (0, 0), (23, 59));
    // "캐시픽업": người nhà tới ngân hàng ở Việt Nam nhận tiền, theo giờ làm việc.
    let counter = schedule(seoul, None, false, 30, 120, (8, 0), (17, 0));
    let mut new = false;
    // Hai cách dùng chung tỷ giá: báo giá VN03 (tài khoản) và VN06 (tiền mặt) giống nhau (23/12/2026).
    for (payout, method, sched) in [
        ("VN_BANK_ACCOUNT", E9PAY_ACCOUNT, account),
        ("CASH_PICKUP", E9PAY_CASH, counter),
    ] {
        let (fee, limit_usd) = parse_e9pay_fee(&html, method)
            .with_context(|| format!("e9pay: không thấy phí/hạn mức của {payout}"))?;
        // Phí cố định mỗi giao dịch, không chia bậc; số tiền phải lớn hơn phí (phí trừ vào tiền nạp).
        let bands = [FeeBand {
            min: fee + Decimal::ONE,
            max: (limit_usd * quote.krw_per_usd).floor(),
            fee,
        }];
        let spec = ProviderSpec { payout, ..E9PAY };
        let (_, added) = save(st, &spec, sched, quote.rate.clone(), &bands).await?;
        new |= added;
    }
    Ok(new)
}

pub async fn scrape_cross(st: &AppState) -> anyhow::Result<bool> {
    let base = "https://www.crossenf.com";
    let mut f = Fetcher::new(&st.http);
    let robots = f.robots(base).await?;
    let page = parse_cross(&f.page(base, "/ko/remittance/vietnam", &robots).await?)
        .context("cross: không đọc được tỷ giá/phí Việt Nam")?;
    let rate = page.rate.rate;
    // Hạn mức công bố theo VND → đổi sang KRW (số tiền gửi gồm cả phí trừ vào). Làm tròn (tối thiểu
    // lên 1.000 ₩, tối đa xuống 10.000 ₩) để biểu phí không đổi phiên bản mỗi khi tỷ giá nhích.
    let thousand = Decimal::from(1_000);
    let ten_thousand = Decimal::from(10_000);
    let min = page
        .min_vnd
        .map(|v| (v / rate / thousand).ceil() * thousand + page.fee)
        .unwrap_or(page.fee + Decimal::ONE);
    let max = page
        .max_vnd
        .map(|v| (v / rate / ten_thousand).floor() * ten_thousand + page.fee)
        .unwrap_or(Decimal::from(5_000_000));
    let bands = [FeeBand {
        min,
        max,
        fee: page.fee,
    }];
    // Hãng ghi "은행계좌 1분 이내" (về tài khoản ngân hàng trong 1 phút).
    let sched = schedule(chrono_tz::Asia::Seoul, None, true, 1, 5, (0, 0), (23, 59));
    let (product_id, new) = save(st, &CROSS, sched, page.rate, &bands).await?;
    let promo = AutoPromo {
        title: "Miễn phí lần chuyển đầu tiên",
        kind: "FEE_WAIVER",
        value: Decimal::ZERO,
        new_customer_only: true,
        terms: "Trang của Cross ghi: miễn phí chuyển tiền cho lần gửi đầu tiên.".into(),
        source_url: CROSS.product_url,
    };
    let current = page.first_free.then_some(&promo);
    if sync_promo(&st.pool, product_id, current).await? {
        st.compare_cache.bump();
    }
    Ok(new)
}

/// Chạy các hãng tuần tự; lỗi của hãng này không chặn hãng khác.
pub async fn run_all(st: &AppState) {
    match scrape_dcom(st).await {
        Ok(new) => tracing::info!(new, "scrape.dcom xong"),
        Err(e) => tracing::warn!(error = %e, "scrape.dcom lỗi"),
    }
    match scrape_brastel(st).await {
        Ok(new) => tracing::info!(new, "scrape.brastel xong"),
        Err(e) => tracing::warn!(error = %e, "scrape.brastel lỗi"),
    }
    match scrape_e9pay(st).await {
        Ok(new) => tracing::info!(new, "scrape.e9pay xong"),
        Err(e) => tracing::warn!(error = %e, "scrape.e9pay lỗi"),
    }
    match scrape_cross(st).await {
        Ok(new) => tracing::info!(new, "scrape.cross xong"),
        Err(e) => tracing::warn!(error = %e, "scrape.cross lỗi"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn robots_rules() {
        let r = "User-agent: *\nDisallow:\n";
        assert!(robots_allowed(r, USER_AGENT, "/vi/fx-rate"));
        let r = "User-agent: *\nAllow: /\nDisallow: /*?_rsc=\nUser-agent: meta-externalagent\nDisallow: /\n";
        assert!(robots_allowed(r, USER_AGENT, "/rates"));
        assert!(!robots_allowed(r, USER_AGENT, "/x?_rsc=1"));
        assert!(!robots_allowed(r, "meta-externalagent", "/rates"));
        let r = "User-agent: *\nDisallow: /private\nAllow: /private/rates\n\nUser-agent: WischeckBot\nDisallow: /\n";
        assert!(!robots_allowed(r, USER_AGENT, "/public"));
        let r = "User-agent: *\nDisallow: /private\nAllow: /private/rates\n";
        assert!(robots_allowed(r, USER_AGENT, "/private/rates/today"));
        assert!(!robots_allowed(r, USER_AGENT, "/private/x"));
        assert!(robots_allowed("", USER_AGENT, "/"));
    }

    #[test]
    fn tokens_and_numbers() {
        let t = text_tokens("<td>1,000 - 30,000</td>\n<td rowspan=\"1\">¥400</td><td>&nbsp;</td>");
        assert_eq!(t, vec!["1,000 - 30,000", "¥400"]);
        assert_eq!(
            numbers("From ¥1,000 to ¥30,000"),
            vec![dec!(1000), dec!(30000)]
        );
        assert_eq!(numbers("VND 161.0000"), vec![dec!(161.0000)]);
        assert_eq!(numbers("160.80 VND."), vec![dec!(160.80)]);
    }

    const DCOM_RATE: &str = r#"<caption align="top" >Cập nhật lúc:  2026-12-22 12:02 </caption>
        <tr><td>US Dollar (USD)</td><td><table><tr><td align="center">USD 0.0067</td></tr></table></td></tr>
        <tr><td colspan="1" style="vertical-align: middle;" >Viet Nam Dong (VND)</td>
        <td align="center" colspan="1"><table border="1"><tr>
        <td align="center">VND 161.0000</td></tr></table></td>
        <td><table><tr><td algin="center">JPY 0.006223</td></tr></table></td></tr>"#;

    const DCOM_FEES: &str = r#"<h2>CHUYỂN ĐẾN VIỆT NAM VÀ INDONESIA</h2><span>(Áp dụng cho chuyển khoản)</span>
        <table class="table table-bordered fee-table"><thead><tr><th>Số tiền chuyển</th><th>Phí dịch vụ</th></tr></thead>
        <tbody><tr><td>1,000 - 30,000</td><td rowspan="1">¥400</td><td rowspan="1">40 điểm</td>
        <td rowspan="4"><span>DCOM sẽ thu phụ phí ¥2,500 đối với giao dịch nhận bằng tiền Yên.</span></td></tr>
        <tr></tr><tr><td>30,001 - 250,000</td><td>¥1,000</td><td>100 điểm</td></tr>
        <tr><td>250,001 - 1,000,000</td><td>¥1,750</td><td>175 điểm</td></tr></tbody></table>
        <h2>CHUYỂN ĐẾN PHILIPPINES</h2><table><tr><td>1,000 - 50,000</td><td>¥999</td></tr></table>"#;

    #[test]
    fn dcom_pages() {
        let r = parse_dcom_rate(DCOM_RATE).unwrap();
        assert_eq!(r.rate, dec!(161.0000));
        assert_eq!(
            r.updated_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 22, 3, 2, 0).unwrap())
        );
        let b = parse_dcom_fees(DCOM_FEES);
        assert_eq!(
            b,
            vec![
                FeeBand {
                    min: dec!(1000),
                    max: dec!(30000),
                    fee: dec!(400)
                },
                FeeBand {
                    min: dec!(30001),
                    max: dec!(250000),
                    fee: dec!(1000)
                },
                FeeBand {
                    min: dec!(250001),
                    max: dec!(1000000),
                    fee: dec!(1750)
                },
            ]
        );
        let (tiers, min, max) = bands_to_tiers(&b).unwrap();
        assert_eq!((min, max), (dec!(1000), dec!(1000000)));
        let fee = |x| tiers.iter().find(|t| t.contains(x)).map(|t| t.fee(x));
        assert_eq!(fee(dec!(30000)), Some(dec!(400)));
        assert_eq!(fee(dec!(30001)), Some(dec!(1000)));
        assert_eq!(fee(dec!(1000000)), Some(dec!(1750)));
    }

    const BRASTEL_RATE: &str = r#"<h2>Today's rate<span class="small last-update">Last update
        : 2026/12/22 23:19</span></h2>
        <tr class="row all" data-marker="all-BR"><td class="col-xchg-rate"><div class="content">25.10 BRL</div></td></tr>
        <tr class="row all" data-marker="all-V1"><td class="col-country"><div class="row">
        <div class="col-xs-12 col-sm-8 v-middle">Vietnam<span style="display: none">I0001-0025-0010</span></div></div></td>
        <td class="col-base-cur"><div class="content">1 JPY =
            </div></td>
        <td class="col-xchg-rate"><div class="content">
            160.80 VND</div></td></tr>"#;

    // Cấu trúc thật của /eng/fees (22/12/2026): "¥" nằm trong <span> riêng.
    const BRASTEL_FEES: &str = r#"<div class="transfer-fees-container country-PH"><table class="fees-data">
        <tr><td>From ¥1,000 to ¥50,000</td><td><span class="currency-before">¥</span>999</td></tr></table></div>
        <div class="transfer-fees-container country-V1"><table class="fees-data"><thead><tr>
        <th class="amount">Transfer Amount</th><th class="fee-value">Transfer Fee</th></tr></thead><tbody>
        <tr class="first"><td class="amount first-col">From ¥1,000 to ¥30,000</td>
        <td class="fee-value col-value">
        <span class="currency-before">¥</span>390</td></tr>
        <tr class=""><td class="amount first-col">From ¥30,001 to ¥300,000</td>
        <td class="fee-value col-value"><span class="currency-before">¥</span>880</td></tr>
        <tr class=""><td class="amount first-col">From ¥300,001 to ¥800,000</td>
        <td class="fee-value col-value"><span class="currency-before">¥</span>1,680</td></tr>
        </tbody></table></div></div>
        <table class="fees-data"><tr><td>Min. remittance amount per transaction</td><td>¥1,000</td></tr></table>"#;

    #[test]
    fn brastel_pages() {
        let r = parse_brastel_rate(BRASTEL_RATE).unwrap();
        assert_eq!(r.rate, dec!(160.80));
        assert_eq!(
            r.updated_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 22, 14, 19, 0).unwrap())
        );
        let b = parse_brastel_fees(BRASTEL_FEES);
        assert_eq!(b.len(), 3);
        assert_eq!(
            b[0],
            FeeBand {
                min: dec!(1000),
                max: dec!(30000),
                fee: dec!(390)
            }
        );
        assert_eq!(
            b[2],
            FeeBand {
                min: dec!(300001),
                max: dec!(800000),
                fee: dec!(1680)
            }
        );
        assert!(parse_brastel_rate("<html></html>").is_none());
        assert!(parse_brastel_fees("<html></html>").is_empty());
    }

    #[test]
    fn e9pay_quote_and_fee() {
        // Phản hồi thật (rút gọn) của /cmm/calcExchangeRate.do ngày 23/12/2026.
        let body = r#"{"data":"{\"LAST_RECPTN_AMOUNT\":\"19441345.2975\",\"RESULT_COD\":\"S\",\"APPLC_EHGT\":\"1341.2136\",\"APPLC_EHGT_DT\":\"20261223\",\"RCVER_EXPECT_RECPT_AMOUNT\":\"19441345\",\"DEFRAY_AMOUNT\":\"1000000\",\"REMIT_FEE\":\"0\",\"APPLC_EHGT_TIME\":\"202233\",\"LIMIT_AMOUNT\":\"5000.0099\"}","responseCode":"S","responseMsg":""}"#;
        let q = parse_e9pay_quote(body).unwrap();
        assert_eq!(q.rate.rate, dec!(19.441345));
        assert_eq!(q.krw_per_usd, dec!(1341.2136));
        assert_eq!(
            q.rate.updated_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 23, 11, 22, 33).unwrap())
        );
        assert!(parse_e9pay_quote(r#"{"data":"{\"RESULT_COD\":\"F\"}"}"#).is_none());
        let html = r#"<div class="tit_box"><p>계좌송금</p><span>베트남 계좌로 바로 송금이 되는 계좌송금 서비스입니다.</span></div>
            <div class="desc"><div class="left_box"><div class="box"><p>1회 송금 한도</p><span>$ 5,000</span></div>
            <div class="box"><p>건당 수수료</p><span>₩ 5,000</span></div></div></div></dd></dl>
            <dl><dd><p>캐시픽업</p><p>건당 수수료</p><span>₩ 7,000</span></dd></dl>"#;
        assert_eq!(
            parse_e9pay_fee(html, E9PAY_ACCOUNT),
            Some((dec!(5000), dec!(5000)))
        );
        assert_eq!(parse_e9pay_fee("<html></html>", E9PAY_ACCOUNT), None);
        let cash = r#"<dl><dd><p>캐시픽업</p><span>베트남 현지 은행에 직접 찾아가 돈을 수령하는 송금 서비스입니다.</span>
            <p>1회 송금 한도</p><span>$ 5,000</span><p>건당 수수료</p><span>₩ 7,000</span></dd></dl>"#;
        assert_eq!(
            parse_e9pay_fee(cash, E9PAY_CASH),
            Some((dec!(7000), dec!(5000)))
        );
    }

    #[test]
    fn cross_page() {
        // Trích từ HTML thật của /ko/remittance/vietnam ngày 23/12/2026.
        let html = r#"<p>1,000,000원을 보내면 19,349,000 VND를 받습니다</p><span>100 VND = 5.1681원</span>
            <span>2026-12-23 22:08 KST 기준</span><td>은행계좌</td><td>200,000 VND ~ 100,000,000 VND</td>
            <td>건당 5,000원, 첫 송금은 수수료 면제</td><td>1분 이내</td>"#;
        let p = parse_cross(html).unwrap();
        assert_eq!(p.rate.rate, dec!(19.349471));
        assert_eq!(p.fee, dec!(5000));
        assert!(p.first_free);
        let plain = html.replace(", 첫 송금은 수수료 면제", "");
        assert!(!parse_cross(&plain).unwrap().first_free);
        assert_eq!(p.min_vnd, Some(dec!(200000)));
        assert_eq!(p.max_vnd, Some(dec!(100000000)));
        assert_eq!(
            p.rate.updated_at,
            Some(Utc.with_ymd_and_hms(2026, 12, 23, 13, 8, 0).unwrap())
        );
        assert!(parse_cross("<p>không có gì</p>").is_none());
    }

    #[test]
    fn dcom_atm_deposit() {
        // Rút gọn từ HTML thật của /vi/fee-rate ngày 22/12/2026 (cột: Lawson, Yucho, Seven Bank).
        let html = r#"<h2>PHÍ NẠP VÀ RÚT TIỀN BẰNG THẺ DCOM</h2><table><tr><td>Nạp tiền</td>
            <td><b>¥150</b><br>(Tối đa 50万円/giao dịch)</td>
            <td><b>Dưới ¥110,000: ¥330<br>Trên ¥110,000: ¥450</b><br>(Tối đa 100万円/giao dịch)</td>
            <td><b>¥150</b><br>(Tối đa ¥500,000/giao dịch)</td></tr>
            <tr><td>Rút tiền</td><td><b>¥250</b></td></tr></table>"#;
        assert_eq!(parse_dcom_atm(html), Some((dec!(150), dec!(500000))));
        assert_eq!(parse_dcom_atm("<h2>khác</h2>"), None);
        let bands = with_deposit_fee(&parse_dcom_fees(DCOM_FEES), dec!(150), dec!(500000));
        let got: Vec<_> = bands.iter().map(|b| (b.min, b.max, b.fee)).collect();
        assert_eq!(
            got,
            vec![
                (dec!(1000), dec!(30000), dec!(550)),
                (dec!(30001), dec!(250000), dec!(1150)),
                (dec!(250001), dec!(498250), dec!(1900)),
            ]
        );
    }

    #[test]
    fn cookies_keep_only_name_value() {
        let set = [
            "ASP.NET_SessionId=abc123; path=/; secure; HttpOnly; SameSite=Lax",
            "lang=eng",
            "; path=/",
        ];
        assert_eq!(
            cookie_header(set.into_iter()),
            "ASP.NET_SessionId=abc123; lang=eng"
        );
        assert_eq!(cookie_header(std::iter::empty()), "");
    }

    #[test]
    fn maintenance_and_review() {
        let jst = |d, h, m| {
            Tokyo
                .with_ymd_and_hms(2026, 12, d, h, m, 0)
                .unwrap()
                .with_timezone(&Utc)
        };
        assert!(brastel_maintenance(jst(23, 4, 30))); // thứ Tư 04:30
        assert!(brastel_maintenance(jst(22, 22, 0))); // thứ Ba 22:00
        assert!(!brastel_maintenance(jst(24, 12, 0))); // thứ Năm 12:00
        assert!(!needs_review(dec!(160.8), Some(dec!(161.48))));
        assert!(needs_review(dec!(181.48), Some(dec!(161.48))));
        assert!(!needs_review(dec!(181.48), None));
    }
}
