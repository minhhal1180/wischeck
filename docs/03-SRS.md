# WISCHECK — ĐẶC TẢ YÊU CẦU PHẦN MỀM (SRS)

| Thuộc tính | Giá trị |
|---|---|
| Phiên bản | 1.1 (đồ án tốt nghiệp) |
| Ngày | 18/12/2026 |
| Chuẩn tham chiếu | Cấu trúc theo ISO/IEC/IEEE 29148 (kế thừa IEEE 830) |
| Nền tảng | Rust (axum, sqlx, tokio, Askama + htmx), PostgreSQL 16 — 1 binary, 1 CSDL |
| Tài liệu liên quan | [01-ke-hoach-phat-trien.md](01-ke-hoach-phat-trien.md) · [02-URD.md](02-URD.md) · [04-API.md](04-API.md) · [openapi.yaml](openapi.yaml) |

---

## 1. Giới thiệu

### 1.1 Mục đích
SRS đặc tả **hệ thống phải làm gì và đạt chất lượng ra sao** để đáp ứng URD. Người đọc chính: nhóm sinh viên thực hiện, giảng viên hướng dẫn và hội đồng đánh giá.

### 1.2 Phạm vi hệ thống
Wischeck là **một web app duy nhất** thuộc đồ án tốt nghiệp. Không có app native, không có API công khai cho bên thứ ba. Toàn bộ hệ thống là **một binary Rust** (`wischeck`) cùng **một CSDL PostgreSQL**:
- **Giao diện:** trang HTML render ở server bằng Askama; tương tác bằng htmx; biểu đồ bằng uPlot. Gồm trang người dùng, trang cho người nhận và trang quản trị.
- **JSON API `/api/v1`:** cùng gọi lớp service với giao diện; dùng cho biểu đồ, kiểm thử tự động và được tài liệu hóa bằng OpenAPI.
- **Job nền** (`tokio-cron-scheduler`, chạy trong cùng tiến trình): kéo tỷ giá, đánh giá cảnh báo, nhắc nhở, gửi thông báo Telegram/Email.

**Mức ưu tiên** của mỗi nhóm yêu cầu (theo Kế hoạch §4.2): **P1** lõi (tuần 1–8), **P2** mở rộng (tuần 9–12), **P3** tùy chọn (tuần 13–14), **HPT** hướng phát triển. Yêu cầu HPT được giữ lại để tham khảo, **không triển khai trong đồ án**.

Hệ thống **không** thực hiện, khởi tạo hay giữ bất kỳ giao dịch chuyển tiền nào.

### 1.3 Thuật ngữ & ký hiệu

| Ký hiệu | Ý nghĩa | Đơn vị |
|---|---|---|
| `A` | Số tiền người dùng nhập | ngoại tệ (chế độ SEND) hoặc VND (chế độ RECEIVE) |
| `P` | Tổng số tiền người gửi bỏ ra (out-of-pocket) | ngoại tệ |
| `C` | Số tiền được quy đổi sang VND | ngoại tệ |
| `F(x)` | Phí chuyển phía gửi khi số tiền quy đổi hoặc số tiền gửi là x | ngoại tệ |
| `Fr` | Phí phía nhận (nếu có) | VND |
| `R` | Tỷ giá nhà cung cấp áp dụng: số VND cho 1 đơn vị ngoại tệ | VND/đơn vị |
| `M` | Tỷ giá thị trường (mid-market) | VND/đơn vị |
| `V` | Số VND thực nhận | VND |
| `V*` | Mốc chuẩn: `P × M` | VND |
| `TC` | Tổng chi phí thực: `V* − V` | VND |

Các thuật ngữ khác xem [URD §1.3](02-URD.md#13-thuật-ngữ).

### 1.4 Quy ước mã yêu cầu
- `FR-<MODULE>-<số>`: yêu cầu chức năng.
- `NFR-<số>`: yêu cầu phi chức năng.
- `BR-<số>`: quy tắc nghiệp vụ.
- Mức ưu tiên: **M** = bắt buộc, **S** = nên có, **C** = có thì tốt (theo MoSCoW).

---

## 2. Mô tả tổng quan

### 2.1 Bối cảnh hệ thống

```mermaid
flowchart TB
  U[Người gửi<br/>Guest/Member] -- HTTPS --> APP
  R[Người nhận] -- link tạm thời --> APP
  OPS[Quản trị dữ liệu / Admin] --> APP
  subgraph APP["wischeck (1 binary)"]
    WEB[HTML Askama + htmx]
    API[JSON /api/v1]
    JOBS[Job nền]
  end
  APP <--> DB[(PostgreSQL)]
  JOBS -- kéo mỗi 60 phút --> FXP[Nguồn tỷ giá miễn phí]
  JOBS -- adapter tự động/mô phỏng --> PROV[Nguồn dữ liệu nhà cung cấp]
  JOBS -- gửi tin --> CH[Telegram / Email]
  CH -- webhook Telegram --> APP
  APP -- click-out 302 --> SITE[Website nhà cung cấp]
```

### 2.2 Lớp người dùng
Như URD §2.1. Trong đồ án triển khai: Guest, Member, Recipient, Data Ops, Admin, System. Moderator và Partner thuộc HPT.

### 2.3 Môi trường vận hành
- Trình duyệt: Chrome Android (2 bản mới nhất), Safari iOS ≥ 15, WebView/in-app browser của Zalo, LINE, Messenger, Facebook; trình duyệt máy tính hiện đại.
- Máy chủ: 1 VM/container Linux (x86_64 hoặc arm64) thuộc free tier hoặc credit sinh viên; Rust stable (ghi trong `rust-toolchain.toml`). Chạy cục bộ bằng `docker compose`.

### 2.4 Ràng buộc thiết kế & triển khai
| Mã | Ràng buộc |
|---|---|
| CON-01 | Rust stable cho toàn bộ phía server; giao diện render bằng Askama. JS chỉ gồm htmx và uPlot (tải tĩnh, không bước build JS). Không dùng Service Worker, Web Push, Geolocation API hay chế độ offline |
| CON-02 | Mọi phép tính tiền và tỷ giá dùng `rust_decimal::Decimal`. Crate `domain` và `quote-engine` bật `#![deny(clippy::float_arithmetic)]` |
| CON-03 | Các crate nghiệp vụ (`domain`, `quote-engine`, `eta`, `insights`) không được phụ thuộc vào IO (tokio, sqlx, reqwest) |
| CON-04 | API trao đổi số tiền và tỷ giá dưới dạng **chuỗi thập phân** (ví dụ `"100000"`, `"171.30"`), không dùng số JSON |
| CON-05 | Spec OpenAPI sinh bằng `utoipa` phải khớp với [openapi.yaml](openapi.yaml) (CI kiểm tra) |
| CON-06 | Chi phí vận hành ≈ 0đ: chỉ dùng dịch vụ miễn phí/free tier; không dùng Redis, message broker hay object storage. Dữ liệu cá nhân chỉ gồm email và Telegram chat id của người thử nghiệm, xóa sau khi bảo vệ |

### 2.5 Giả định & phụ thuộc
- Có nguồn tỷ giá miễn phí bao gồm VND, cập nhật ít nhất hằng ngày, có dữ liệu lịch sử để nạp ngược.
- Dữ liệu phí/tỷ giá nhà cung cấp chủ yếu được nhập tay từ máy tính phí công khai.
- Telegram Bot API và dịch vụ email free tier đủ cho quy mô thử nghiệm.

---

## 3. Mô hình tính toán (Quote Engine)

> Crate `quote-engine`, thuần Rust, không IO. Mọi hàm là hàm thuần nhận `QuoteInput` cùng dữ liệu sản phẩm và trả `QuoteResult`.

### 3.1 Dữ liệu sản phẩm dùng để tính

```rust
pub struct ProductSnapshot {
    pub product_id: ProductId,
    pub fee_mode: FeeMode,            // Deducted | OnTop
    pub fee_tiers: Vec<FeeTier>,      // sắp xếp theo min_amount
    pub rate_tiers: Vec<RateTier>,    // tỷ giá có thể thay đổi theo số tiền; ít nhất 1 bậc
    pub payout_fee_vnd: Decimal,      // Fr
    pub limits: Limits,               // min/max mỗi lần, mỗi ngày, mỗi tháng
    pub vnd_rounding: VndRounding,    // Floor1 | Floor1000 | Round1000 ...
    pub rate_captured_at: OffsetDateTime,
    pub rate_source: RateSource,      // PublicApi | Scrape | Manual | Simulated
}

pub struct FeeTier {
    pub min_amount: Decimal, pub max_amount: Option<Decimal>,
    pub fixed: Decimal, pub pct: Decimal,               // pct dạng 0.005 = 0,5%
    pub min_fee: Option<Decimal>, pub max_fee: Option<Decimal>,
    pub basis: FeeBasis,                                 // OnConverted | OnSendAmount
}
```

`F(x) = clamp(fixed + pct × x, min_fee, max_fee)`, với bậc được chọn theo `x` nằm trong `[min_amount, max_amount)`.

### 3.2 Chế độ SEND — người dùng nhập số tiền bỏ ra `A`

**Chuẩn hóa (BR-08):** mọi sản phẩm được tính trên **cùng tổng số tiền bỏ ra** `P = A`.

| fee_mode | Cách tìm `C` | Ghi chú |
|---|---|---|
| `Deducted` (trừ vào tiền gửi) | `C = A − F(A)` | Phí tính trên `A` |
| `OnTop` (cộng thêm) | Tìm `C` sao cho `C + F(C) = A` | Duyệt từng bậc phí: `C = (A − fixed)/(1 + pct)`, chọn nghiệm nằm trong khoảng của bậc; có min/max fee thì xử lý theo nhánh. Làm tròn xuống theo đơn vị nhỏ nhất của ngoại tệ (JPY/KRW: 1; USD/TWD: 0,01) |

Sau đó:

```
R   = rate_tier(C).rate  (+ boost nếu có ưu đãi, BR-04)
V   = round_vnd(C × R) − Fr                     (BR-07)
V*  = A × M
TC  = V* − V
fee_cost_vnd    = (A − C) × M + Fr              // phí niêm yết quy theo tỷ giá thị trường
fx_markup_vnd   = C × (M − R)                   // phí ẩn qua tỷ giá
markup_pct      = (M − R) / M × 100            // đơn vị: phần trăm, làm tròn 4 chữ số thập phân
total_cost_pct  = TC / V* × 100
```

**Bất biến (property test bằng `proptest`):** `fee_cost_vnd + fx_markup_vnd + rounding_loss = TC`, trong đó `rounding_loss = C×R − round_vnd(C×R)`, với `0 ≤ rounding_loss < đơn vị làm tròn`.

**Điều kiện hợp lệ:** `limits.min ≤ C ≤ limits.max` (hoặc theo `A` tùy nhà cung cấp, cấu hình `limit_basis`). Nếu không thỏa thì `eligible = false` kèm `ineligible_reason`.

### 3.3 Chế độ RECEIVE — người dùng nhập số VND mong muốn `T`

```
C = ceil_unit( (T + Fr) / R )                    // R lấy theo bậc; lặp nếu C làm đổi bậc
P = C + F(C)            nếu OnTop
P = nghiệm nhỏ nhất của  P − F(P) ≥ C   nếu Deducted   (giải theo bậc, rồi kiểm tra lại)
```
Xếp hạng theo `P` tăng dần (BR-01). Các chỉ số chi phí tính như §3.2 với `A := P`.

### 3.4 Ví dụ kiểm thử chuẩn (golden test)

`M = 172.00`, `A = 100000 JPY`, chế độ SEND, `Fr = 0`, làm tròn `Floor1`:

| Sản phẩm | fee | R | C | V | TC | fee_cost_vnd | fx_markup_vnd |
|---|---|---|---|---|---|---|---|
| B | 980 Deducted | 171.30 | 99020 | 16962126 | 237874 | 168560 | 69314 |
| A | 0 | 169.42 | 100000 | 16942000 | 258000 | 0 | 258000 |
| C | 1500 Deducted | 171.90 | 98500 | 16932150 | 267850 | 258000 | 9850 |
| D | 500 OnTop | 171.00 | 99500 | 17014500 | 185500 | 86000 | 99500 |

Kiểm tra D: `C + 500 = 100000` → `C = 99500`; `V = 99500 × 171 = 17.014.500`; `TC = 17.200.000 − 17.014.500 = 185.500` = `500×172 (86.000) + 99500×1 (99.500)` ✓. Thứ hạng đúng: **D > B > A > C**.

### 3.5 Áp dụng ưu đãi (BR-04)

| Loại ưu đãi | Tác động |
|---|---|
| `FeeWaiver` | `F(x) = 0` (hoặc giảm tới `value`) |
| `RateBoostAbs` | `R := R + value` (VND/đơn vị) |
| `RateBoostPct` | `R := R × (1 + value)` |
| `FixedBonusVnd` | `V := V + value` |
| `Cashback` | Không cộng vào `V`; hiển thị riêng dòng "hoàn tiền ~x" |

Mỗi sản phẩm chỉ áp dụng **1** ưu đãi, chọn ưu đãi cho `V` lớn nhất (SEND) hoặc `P` nhỏ nhất (RECEIVE).

### 3.6 Gộp đơn và gửi lẻ (F11)
Input: tổng `T` (ngoại tệ) trong `k` tháng; danh sách tần suất `n ∈ {k, k/2, k/3, 1}`.
```
for n in options:
    a = T / n
    best = argmax_p V_p(a)  (chế độ SEND, không áp ưu đãi người mới trừ khi user bật và chỉ cho lần đầu)
    total_cost(n) = n × TC_best(a)
saving(n) = total_cost(k) − total_cost(n)
```

### 3.7 Tối ưu chia luồng (F12)
Bài toán: chọn tối đa `K ≤ 3` phần `(p_i, x_i)` (một sản phẩm có thể xuất hiện ≥ 2 lần nếu hạn mức cho phép, tính là các giao dịch riêng) sao cho `Σ x_i = A`, `x_i` thỏa hạn mức, cực đại `Σ V_{p_i}(x_i)`.

Thuật toán (quy hoạch động trên lưới rời rạc):
```
step s = max(unit_min(currency), ceil(A / 400))        // ≤ 400 điểm lưới
g[k][a] = tổng V lớn nhất khi dùng đúng k phần cho tổng a·s
g[0][0] = 0
for k in 1..=K:
  for a in 0..=A/s:
    g[k][a] = max over p, b ≤ a ( g[k-1][a-b] + V_p(b·s) ),  với V_p hợp lệ
Kết quả: max_k g[k][A/s]; truy vết để lấy phương án.
```
Độ phức tạp: `O(K · |P| · N²)` với `N ≤ 400`, `|P| ≤ 40`, tức khoảng 19 triệu phép tính, < 50 ms trên 1 core. Kết quả cache theo `(corridor, A, filter_hash, data_version)`.

Chỉ trả phương án chia khi `gain ≥ max(50.000đ, 0,1% × V*)` (BR-17). Trả tối đa 3 phương án tốt nhất có số phần khác nhau.

### 3.8 Nhãn xu hướng (F04) — crate `insights`
```
series = giá đóng cửa ngày của M (giờ VN 23:59) trong 30 ngày (và 90 ngày), không tính hôm nay
require len(series) ≥ 20 (30d) hoặc ≥ 60 (90d), nếu không thì trả None
pct_rank = |{x ∈ series : x < M_now}| / len(series)
dev      = (M_now − mean(series)) / mean(series)
label:
  pct_rank ≥ 0.80 → VERY_GOOD   ("Cao trong 30 ngày qua")
  ≥ 0.60          → GOOD
  ≥ 0.40          → NEUTRAL
  ≥ 0.20          → POOR        ("Thấp hơn trung bình ~|dev|%")
  else            → VERY_POOR   ("Thấp trong 30 ngày qua — nếu chưa gấp có thể cân nhắc chờ")
```
Câu chữ mô tả quá khứ, luôn kèm miễn trừ trách nhiệm (BR-13).

### 3.9 Gợi ý ngày gửi (F07)
- `delta_vs_yesterday = V_best(today, A) − V_best(yesterday_same_hour, A)`, với `V_best` là thực nhận lớn nhất của các sản phẩm thỏa bộ lọc đã lưu của người dùng.
- Cửa sổ gợi ý = `[payday_adjusted, payday_adjusted + window_days]`, với `payday_adjusted` lùi về ngày làm việc trước đó nếu rơi vào ngày nghỉ (cấu hình `payday_shift_rule` theo quốc gia).
- Hệ thống không dự báo tương lai.

### 3.10 ETA (crate `eta`)
Input: `submitted_at` (UTC), `ProductSchedule { speed_class, processing_minutes_p50, processing_minutes_p90, cutoffs: [(weekday, local_time)], operates_weekend_source, operates_weekend_payout, payout_hours_vn }`, lịch lễ của nước gửi và VN.
```
1. Quy đổi submitted_at sang giờ địa phương nước gửi.
2. Nếu sau cut-off hoặc rơi vào ngày nghỉ (và không xử lý cuối tuần) → dời tới đầu ngày làm việc kế tiếp của nước gửi.
3. t1 = t0 + processing_minutes_p50 ; t2 = t0 + processing_minutes_p90
4. Nếu payout không chạy cuối tuần/ngày lễ VN và t1 hoặc t2 rơi vào đó → dời tới giờ mở của ngày làm việc kế tiếp (payout_hours_vn.start).
5. Trả { earliest: t1, latest: t2, delayed_by_holiday: bool, explanation_code }.
```
`explanation_code` được ánh xạ sang câu tiếng Việt ở frontend, ví dụ `WEEKEND_PAYOUT_NEXT_MONDAY` → "Hôm nay thứ Bảy, kênh này thường giải ngân vào sáng thứ Hai".

### 3.11 Quy đổi lương & tăng ca (F20)
```
gross = base_hourly × (regular_hours + Σ_k overtime_hours_k × multiplier_k(country)) + bonus
```
Hệ số mặc định nằm trong bảng `overtime_rules(country, kind, multiplier, source_url)` do Admin cấu hình [CẦN XÁC NHẬN giá trị]. Kết quả gồm `gross` (ngoại tệ), `gross × M` (VND) và `V_best(gross)`.

---

## 4. Yêu cầu chức năng

### 4.1 CAL — So sánh thực nhận (F01) · P1

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-CAL-001 | Hệ thống cho phép chọn hành lang trong danh sách `corridors.status = ACTIVE` | M |
| FR-CAL-002 | Hệ thống nhận `mode ∈ {SEND, RECEIVE}`, `amount` (chuỗi thập phân > 0, ≤ 10⁹), kiểm tra số chữ số thập phân theo loại tiền | M |
| FR-CAL-003 | Hệ thống tính `QuoteResult` cho mọi sản phẩm thỏa BR-02 theo §3.2 hoặc §3.3 | M |
| FR-CAL-004 | Hệ thống xếp hạng theo BR-01; sản phẩm `eligible=false` xếp cuối, kèm lý do | M |
| FR-CAL-005 | Mỗi kết quả gồm: V, P, C, R, M, fee_cost_vnd, fx_markup_vnd, markup_pct, total_cost_pct, delta_vs_best, ETA, nhãn độ tươi, ưu đãi áp dụng, nguồn dữ liệu, thời điểm cập nhật | M |
| FR-CAL-006 | Hệ thống sinh câu tóm tắt phí ẩn (template i18n) cho mỗi kết quả | M |
| FR-CAL-007 | Kết quả được cache trong bộ nhớ 60 giây theo khóa `(corridor, mode, amount, filters, apply_promos, data_version)`; `data_version` tăng khi có tỷ giá/phí mới hoặc mọi thao tác ghi trong `/admin`. Mỗi lượt so sánh vẫn có `comparison_id` riêng và được ghi lại | M |
| FR-CAL-008 | Mỗi lượt so sánh được lưu ẩn danh (`comparisons`), sinh `comparison_id` (ULID) để gắn với click-out và chia sẻ | M |
| FR-CAL-009 | Hệ thống cung cấp endpoint click-out `GET /v1/out/{product_id}?cid=` ghi nhận rồi trả 302 tới website nhà cung cấp (`website_url`) | M |
| FR-CAL-010 | Người dùng báo sai giá (`price_reports`); ≥ 3 báo cáo/1 giờ/sản phẩm thì tự gắn cờ `under_review` (BR-21) | S |
| FR-CAL-011 | Khi người dùng đổi số tiền hoặc bộ lọc, htmx gửi lại yêu cầu (debounce 300 ms) và chỉ thay phần danh sách kết quả | M |

### 4.2 FLT — Bộ lọc & ETA (F02) · P1

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-FLT-001 | Bộ lọc `pay_in[]`: `BANK_TRANSFER, DEBIT_CARD, CREDIT_CARD, CONVENIENCE_STORE, ATM_CASH, LOCAL_EWALLET` | M |
| FR-FLT-002 | Bộ lọc `payout[]`: `VN_BANK_ACCOUNT, MOMO, ZALOPAY, OTHER_EWALLET, CASH_PICKUP, HOME_DELIVERY` | M |
| FR-FLT-003 | Bộ lọc `speed[]`: `INSTANT` (p90 ≤ 15 phút), `SAME_DAY`, `ONE_TO_THREE_DAYS`, tính theo ETA tại thời điểm truy vấn | M |
| FR-FLT-004 | Logic HOẶC trong nhóm, VÀ giữa các nhóm; trả `hidden_count` | M |
| FR-FLT-005 | Tính ETA theo §3.10 cho mỗi sản phẩm, trả theo cả giờ nước gửi và giờ VN | M |
| FR-FLT-006 | Admin quản lý lịch lễ (`holidays`) cho từng quốc gia; nhập hằng năm, hỗ trợ import CSV | M |

### 4.3 RATE — Tỷ giá & biểu đồ (F03 · P1, F04 · P2)

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-RATE-001 | Job kéo tỷ giá thị trường mỗi 60 phút từ nguồn miễn phí chính; lỗi 3 lần liên tiếp thì chuyển sang nguồn dự phòng (tỷ giá Vietcombank, M = trung bình mua chuyển khoản và bán) và ghi log cảnh báo | M |
| FR-RATE-001b | Lệnh `wischeck backfill --days 90` nạp ngược lịch sử tỷ giá từ nguồn miễn phí | M |
| FR-RATE-002 | Lưu `mid_rates` (bảng thường, index `(pair, captured_at)`); materialized view `mid_rates_1d` (đóng cửa theo giờ VN), làm mới sau mỗi lần kéo | M |
| FR-RATE-003 | API lịch sử: `range ∈ {7d, 30d, 90d}`, `interval ∈ {1h, 1d}`; mặc định 1d (7d dùng 1h nếu nguồn có dữ liệu theo giờ); trả `min`, `max`, `avg`, `points[]` (điểm thiếu là `null`) | M |
| FR-RATE-004 | (Tùy chọn) Lớp "tỷ giá kênh tốt nhất" theo thời gian từ `best_quote_snapshots` (lưu mỗi giờ cho số tiền chuẩn của hành lang) | S |
| FR-RATE-005 | API nhãn xu hướng theo §3.8 (P2) | M |
| FR-RATE-006 | Phát sự kiện nội bộ `RateUpdated { pair }` qua `tokio::sync::broadcast` sau mỗi lần ghi tỷ giá mới | M |

### 4.4 LIC — Giấy phép & nhà cung cấp (F10) · P1

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-LIC-001 | Quản lý `licenses` theo nhà cung cấp × quốc gia: cơ quan cấp, loại, số đăng ký, trạng thái, `verified_at`, `verified_by`, link tra cứu, ảnh chụp bằng chứng | M |
| FR-LIC-002 | (HPT) Job tự động đối chiếu với danh sách công bố của cơ quan quản lý. Trong đồ án: nhập tay và ghi `verified_at` | C |
| FR-LIC-003 | Khi trạng thái giấy phép chuyển sang `REVOKED`/`EXPIRED` thì ẩn nhà cung cấp khỏi so sánh trong ≤ 15 phút (vô hiệu cache) | M |
| FR-LIC-004 | Trang hồ sơ nhà cung cấp công khai: thông tin, giấy phép, sản phẩm, hạn mức, hỗ trợ tiếng Việt, (P2) ưu đãi, (P3) đánh giá và hướng dẫn | M |
| FR-LIC-005 | Mục "Cách nộp tiền mặt" trên hồ sơ nhà cung cấp: danh sách chuỗi cửa hàng tiện lợi/ATM hỗ trợ, giờ hoạt động, khung giờ miễn phí phí ATM, dạng văn bản do Data Ops nhập (`products.cash_payin_info` jsonb). Không dùng bản đồ hay định vị | S |

### 4.5 ING — Thu thập dữ liệu · P1

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-ING-001 | Mỗi nguồn là một implementation của trait `RateSource` (xem dưới); cấu hình lịch chạy, timeout và số lần thử lại theo từng nguồn | M |
| FR-ING-002 | Kết quả thu thập qua bước kiểm tra: lệch > 5% so với M, tỷ giá ≤ 0, phí âm, thay đổi phí > 50% so với lần trước → trạng thái `QUARANTINED`, chờ duyệt | M |
| FR-ING-003 | Lưu raw payload (gzip, 30 ngày) để truy vết | S |
| FR-ING-004 | Dashboard admin: trạng thái từng nguồn, lần chạy thành công gần nhất, tỷ lệ lỗi 24 giờ | M |
| FR-ING-005 | (HPT) Feed của đối tác (JSON/CSV qua HTTPS, SFTP…) được worker **chủ động kéo về** bằng adapter `RateSource` (nguồn `PARTNER_FEED`); không mở endpoint nhận dữ liệu đẩy vào | S |
| FR-ING-006 | Adapter tự động chỉ dùng nguồn công khai có điều khoản cho phép, tôn trọng `robots.txt`, tối đa 1 request/10 giây/domain, chạy ≤ 1 lần/giờ | M |
| FR-ING-007 | **Adapter mô phỏng** (`SimulatedSource`): sinh tỷ giá theo kịch bản (tăng dần, giảm dần, dao động quanh ngưỡng) để demo biểu đồ, nhãn xu hướng và cảnh báo; chỉ bật khi `DEMO_MODE=true`, dữ liệu gắn `source = SIMULATED` | M |

```rust
#[async_trait::async_trait]
pub trait RateSource: Send + Sync {
    fn id(&self) -> SourceId;
    fn products(&self) -> &[ProductId];
    /// Trả về snapshot tỷ giá + (tùy chọn) biểu phí cho các sản phẩm của nguồn
    async fn fetch(&self, ctx: &FetchCtx) -> Result<Vec<ProductObservation>, SourceError>;
}
```

### 4.6 ADM — Quản trị · P1

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-ADM-001 | Vai trò `ADMIN`, `DATA_OPS` (cột `role` trên `users`); trang `/admin` chỉ cho các vai trò này; 2FA TOTP là tùy chọn | M |
| FR-ADM-002 | CRUD nhà cung cấp, sản phẩm, biểu phí (có phiên bản, `valid_from`), hạn mức, lịch xử lý, link website | M |
| FR-ADM-003 | Nhập tỷ giá thủ công; maker–checker nếu lệch > 5% (BR-19) | M |
| FR-ADM-004 | Nhật ký kiểm toán (`audit_logs`) cho mọi thao tác ghi: ai, khi nào, giá trị trước/sau, IP | M |
| FR-ADM-005 | Quản lý ticket báo sai giá | M |
| FR-ADM-006 | Báo cáo: lượt so sánh, click-out theo nhà cung cấp, độ tươi dữ liệu, kết quả đo độ chính xác | S |

### 4.7 AUTH — Tài khoản · P2

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-AUTH-001 | Đăng nhập Google (OAuth2/OIDC + PKCE) hoặc OTP email (6 số, hết hạn sau 10 phút, tối đa 5 lần thử). Facebook/Zalo/LINE/Apple: HPT | M |
| FR-AUTH-002 | Phiên đăng nhập phía server (`tower-sessions`, store Postgres), cookie `wc_session` với `HttpOnly; Secure; SameSite=Lax`, hết hạn sau 30 ngày không hoạt động | M |
| FR-AUTH-003 | Mọi request thay đổi dữ liệu (POST/PATCH/DELETE) phải kèm header `X-CSRF-Token` khớp với token trong phiên (htmx gửi tự động qua `hx-headers`) | M |
| FR-AUTH-004 | Liên kết nhiều danh tính vào một tài khoản | S |
| FR-AUTH-005 | Xóa tài khoản: xóa mềm ngay, xóa cứng/ẩn danh hóa trong ≤ 30 ngày bằng job; xuất dữ liệu cá nhân (JSON) theo yêu cầu | M |

### 4.8 NTF — Thông báo đa kênh · P2

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-NTF-001 | Trait `Channel { async fn send(&self, to: &ChannelAddress, msg: &RenderedMessage) -> Result<DeliveryId, ChannelError> }`. Trong đồ án: implementation **Telegram** và **Email**; LINE/Zalo/Messenger là HPT | M |
| FR-NTF-002 | Liên kết Telegram bằng `link_token` (ngẫu nhiên 128-bit, sống 15 phút) gắn vào deeplink `t.me/<bot>?start=<token>` | M |
| FR-NTF-003 | Webhook Telegram xác thực bằng header `X-Telegram-Bot-Api-Secret-Token` (hoặc dùng long polling khi chạy cục bộ) | M |
| FR-NTF-004 | Outbox pattern: ghi `notifications` trong cùng transaction với sự kiện, worker gửi và thử lại theo backoff mũ (tối đa 5 lần); lỗi vĩnh viễn (bị chặn) thì đặt kênh `DISCONNECTED` | M |
| FR-NTF-005 | Template tin nhắn theo kênh và ngôn ngữ (Askama), có nút deeplink về trang so sánh với tham số sẵn | M |
| FR-NTF-006 | Hỗ trợ lệnh trong chat: `TẮT`/`STOP` (tạm dừng cảnh báo), `TỶ GIÁ` (trả tỷ giá + kênh tốt nhất) | S |

### 4.9 ALR — Cảnh báo tỷ giá (F05) · P2

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-ALR-001 | Loại: `MID_RATE_ABOVE`, `MID_RATE_BELOW`, `RECEIVE_AMOUNT_ABOVE` (với số tiền gửi và danh sách sản phẩm tùy chọn), `CHANGE_PCT_24H`, `TREND_VERY_GOOD` | M |
| FR-ALR-002 | Tối đa 10 cảnh báo `ACTIVE` mỗi người dùng | M |
| FR-ALR-003 | Engine đăng ký `rate.updated`, tải các cảnh báo liên quan theo cặp tiền (index theo `pair, armed`), đánh giá và tạo `alert_events` | M |
| FR-ALR-004 | Trễ từ lúc ghi tỷ giá tới lúc gọi API kênh ≤ 1 phút (p95) | M |
| FR-ALR-005 | Hysteresis & cooldown theo BR-12; khung giờ im lặng theo múi giờ của người dùng | M |
| FR-ALR-006 | Chế độ `ONCE` (tự chuyển `COMPLETED`) và `RECURRING` | M |

### 4.10 PRM — Ưu đãi (F06) · P3
| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-PRM-001 | CRUD ưu đãi (loại theo §3.5, điều kiện, mã, hạn, nguồn, `new_customer_only`, sản phẩm áp dụng) | M |
| FR-PRM-002 | Job hết hạn chạy mỗi 5 phút; ưu đãi hết hạn không được áp dụng (BR-04) | M |
| FR-PRM-003 | Người dùng báo "mã không dùng được"; ≥ 3 lần/24 giờ thì đặt `UNDER_REVIEW` | S |
| FR-PRM-004 | Người dùng gửi ưu đãi mới (vào hàng chờ duyệt) | C |
| FR-PRM-005 | Ưu đãi hãng ghi trên chính trang đang thu thập được đọc tự động mỗi giờ (`origin = AUTO`): còn trên trang thì gia hạn 3 ngày, bị gỡ thì ngừng; ưu đãi quản trị viên đã tắt không tự bật lại | S |

### 4.11 RMD — Nhắc nhở & ngày gửi (F07) · P3
| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-RMD-001 | CRUD nhắc nhở: hành lang, ngày lĩnh lương (1–31 hoặc `LAST_DAY`), số tiền, cửa sổ (0–7 ngày), giờ gửi tin, kênh | M |
| FR-RMD-002 | Job chạy theo giờ, tìm nhắc nhở đến hạn trong múi giờ của người dùng, gửi tin có `delta_vs_yesterday` (§3.9) và nhãn F04 | M |
| FR-RMD-003 | Đánh dấu "đã gửi kỳ này" thì dừng nhắc tới kỳ sau | M |

### 4.12 TOOL — Công cụ tính (F11, F12, F20) · P2
| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-TOOL-001 | API gộp/lẻ theo §3.6 (P2) | M |
| FR-TOOL-002 | API chia luồng theo §3.7, timeout tính toán 500 ms; kèm chế độ đối chứng vét cạn (`?verify=brute`) cho số tiền nhỏ, dùng trong kiểm thử và demo | M |
| FR-TOOL-003 | API quy đổi lương & tăng ca theo §3.11 (P2) | M |

### 4.13 CARD — Phiếu so sánh (F13) · P2
| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-CARD-001 | Render PNG 1080×1350 từ `comparison_id` + `product_id` (+ tên người nhận tùy chọn ≤ 30 ký tự) bằng module `card` (Askama SVG → resvg) | M |
| FR-CARD-002 | Nhúng font hỗ trợ đầy đủ tiếng Việt; kiểm thử snapshot ảnh (`insta` + so sánh pixel) | M |
| FR-CARD-003 | Render khi được yêu cầu tại `/c/{comparison_id}/card.png?product=…`, cache file trên đĩa 30 ngày (không dùng S3/CDN); ảnh chứa QR tới `/c/{comparison_id}` | M |
| FR-CARD-004 | Thời gian render ≤ 300 ms p95 (không tính upload) | S |

### 4.14 REV — Đánh giá (F08) · HPT
> Hướng phát triển: không triển khai trong đồ án.

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-REV-001 | Gửi đánh giá với các trường cấu trúc ở URD F08 | M |
| FR-REV-002 | Tải ảnh bằng chứng (JPEG/PNG/HEIC ≤ 8 MB) qua presigned URL; quét malware; OCR trích `provider`, `date`, `amount` | M |
| FR-REV-003 | Tự động che số tài khoản, số điện thoại, họ tên trong văn bản (regex + từ điển) trước khi lưu bản công khai | M |
| FR-REV-004 | Hàng chờ kiểm duyệt; duyệt/từ chối theo lý do chuẩn; ảnh gốc bị xóa ≤ 7 ngày sau khi có quyết định (BR-18) | M |
| FR-REV-005 | Chỉ số tổng hợp theo nhà cung cấp (materialized view, làm mới mỗi giờ), chỉ hiển thị khi `n ≥ 5` | M |
| FR-REV-006 | Bình chọn "hữu ích", báo cáo vi phạm, phản hồi từ tài khoản đối tác đã xác minh | S |

### 4.15 GUIDE — Hướng dẫn eKYC (F09) · P3 (2–3 bài mẫu, lưu Markdown trong CSDL)
| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-GUI-001 | CMS nội dung theo nhà cung cấp × quốc gia: các bước, ảnh đúng/sai, lỗi thường gặp, thuật ngữ song ngữ | M |
| FR-GUI-002 | Phiên bản nội dung, `reviewed_at`; quá 180 ngày thì gắn nhãn "Có thể đã cũ" | M |
| FR-GUI-003 | SSR đầy đủ, có metadata SEO và dữ liệu cấu trúc `HowTo` | S |

### 4.16 DOC — Kiểm tra hồ sơ (F16) · HPT
> Hướng phát triển: không triển khai trong đồ án.

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-DOC-001 | Rule engine: `doc_rules(country, provider_id?, purpose, amount_min, amount_max, documents[])`; khớp rule cụ thể nhất (có provider > không có provider) | M |
| FR-DOC-002 | Mỗi tài liệu có `requirement ∈ {REQUIRED, OFTEN_ASKED, RECOMMENDED}`, mô tả, tên gốc tiếng bản địa | M |

### 4.17 SCAM — Kiểm tra lừa đảo (F18) · P3 (bản đơn giản: FR-SCM-001…003 với nguồn là danh sách cấp phép; báo cáo cộng đồng là HPT)
| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-SCM-001 | Nhận dạng loại input: URL/fanpage, số điện thoại (chuẩn E.164), số tài khoản (chỉ chữ số), tên tổ chức (chuẩn hóa không dấu, viết thường) | M |
| FR-SCM-002 | Đối chiếu: (1) danh sách cấp phép (`licenses` + `licensed_entities` import từ cơ quan quản lý, so khớp gần đúng bằng `pg_trgm`); (2) `scam_entities` (khóa là `HMAC-SHA256(pepper, normalized_value)`); (3) cảnh báo chính thức | M |
| FR-SCM-003 | Trả `verdict ∈ {LICENSED, NOT_FOUND, WARNING_OFFICIAL, WARNING_COMMUNITY}` cùng lý do, nguồn và nội dung giáo dục | M |
| FR-SCM-004 | Báo cáo kênh đáng ngờ; chỉ lưu hash và bản che (`****1234`) (BR-15) | M |
| FR-SCM-005 | Giới hạn 30 lượt kiểm tra/giờ/IP để chống dò quét dữ liệu | M |

### 4.18 CMY — Hỏi đáp cộng đồng (F21) · HPT
> Hướng phát triển: không triển khai trong đồ án.

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-CMY-001 | Câu hỏi/trả lời theo `market ∈ {JP, KR, TW, WEST}`, thẻ chủ đề, bình chọn, chấp nhận câu trả lời | M |
| FR-CMY-002 | Tìm kiếm full-text tiếng Việt (Postgres `unaccent` + `tsvector`) | S |
| FR-CMY-003 | Kiểm duyệt trước với tài khoản < 7 ngày; bộ lọc nội dung mời chào đổi tiền (BR-22) | M |

### 4.19 RCV — Recipient View (F14) · P3
| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-RCV-001 | Tạo link với token ngẫu nhiên 128-bit (base62); chỉ lưu `SHA-256(token)` | M |
| FR-RCV-002 | Trang công khai `/r/{token}` hiển thị dòng thời gian từ ETA §3.10; header `noindex`, `Referrer-Policy: no-referrer` | M |
| FR-RCV-003 | Người nhận bấm "Đã nhận được tiền" thì ghi `received_at` và thông báo người gửi | M |
| FR-RCV-004 | Thu hồi link; hết hạn mặc định 7 ngày, tối đa 30 ngày (BR-16) | M |

### 4.20 TAX — Nhật ký & thuế (F15) · HPT
> Hướng phát triển: không triển khai trong đồ án.

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-TAX-001 | CRUD giao dịch đã gửi, đính kèm biên lai (S3, mã hóa SSE-KMS) | M |
| FR-TAX-002 | CRUD người phụ thuộc (tên mã hóa ở mức trường, quan hệ, năm sinh) | M |
| FR-TAX-003 | Tổng hợp theo năm × người phụ thuộc; so với ngưỡng từ bảng `tax_rules(country, year, rule)` [CẦN XÁC NHẬN nội dung] | M |
| FR-TAX-004 | Nhắc hạn theo `tax_deadlines(country, year, kind, date_from, date_to)` | M |
| FR-TAX-005 | Xuất PDF (render bằng `typst` nhúng hoặc dịch vụ PDF) và CSV | S |

### 4.21 – 4.22 (đã loại)
F17 (Sổ thu chi) và F19 (Bản đồ điểm tiền mặt) đã bị loại khỏi phạm vi vì không phù hợp với web app (xem Kế hoạch §5.1a). Thông tin điểm nộp tiền mặt được thay bằng FR-LIC-005.

### 4.23 PTL — Cổng đối tác (trong web app) · HPT
> Hướng phát triển: không triển khai trong đồ án.

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-PTL-001 | Admin cấp tài khoản vai trò `PARTNER` gắn với 1 `provider_id`; đăng nhập như thành viên và bắt buộc 2FA | M |
| FR-PTL-002 | Đối tác chỉ đọc/ghi dữ liệu của nhà cung cấp mình (kiểm tra `provider_id` ở tầng repository) | M |
| FR-PTL-003 | Phản hồi công khai đánh giá (1 phản hồi/đánh giá, sửa được trong 24 giờ) | M |
| FR-PTL-004 | Đề xuất biểu phí/ưu đãi → hàng chờ Data Ops duyệt; không xuất bản trực tiếp | S |
| FR-PTL-005 | Xem thống kê tổng hợp: lượt hiển thị, thứ hạng trung bình, click-out theo ngày (không chứa dữ liệu cá nhân) | S |

---

## 5. Quy tắc nghiệp vụ (Business Rules)

| Mã | Quy tắc |
|---|---|
| BR-01 | **Xếp hạng:** SEND theo `V` giảm dần; RECEIVE theo `P` tăng dần. Nếu bằng nhau thì xét `eta.latest` sớm hơn → điểm đánh giá cao hơn → `provider.slug` theo thứ tự chữ cái. Sản phẩm `eligible=false` luôn xếp cuối |
| BR-02 | **Điều kiện niêm yết:** nhà cung cấp có ≥ 1 giấy phép `VERIFIED`, chưa hết hạn, tại quốc gia nguồn của hành lang; sản phẩm `ACTIVE`; đối tác chi trả tại VN được đánh dấu hợp lệ |
| BR-03 | **Tài trợ:** cờ tài trợ không được tham gia hàm xếp hạng (code review + test bắt buộc: thứ hạng không đổi khi bật/tắt cờ). Thẻ tài trợ hiển thị tách riêng với nhãn "Tài trợ" |
| BR-04 | **Ưu đãi:** chỉ áp dụng khi `apply_promos=true`, ưu đãi `ACTIVE`, `starts_at ≤ now < ends_at`, khớp sản phẩm và số tiền; tối đa 1 ưu đãi/sản phẩm; kết quả đánh dấu `promo_applied` và `first_transfer_only` |
| BR-05 | **Tỷ giá tham chiếu:** dùng bản ghi `M` mới nhất. Nếu bản mới nhất cũ hơn 36 giờ (nguồn miễn phí cập nhật theo ngày) thì không tính phí ẩn (`fx_markup_vnd = null`) và trả cờ `mid_rate_stale` |
| BR-06 | **Độ tươi báo giá:** `fresh_threshold` theo nguồn: PublicApi/Scrape 6 giờ, Manual 72 giờ (nhập tay 2–3 lần/tuần). Vượt ngưỡng thì nhãn `STALE`; quá 7 ngày thì loại khỏi xếp hạng. Ngưỡng cấu hình qua biến môi trường |
| BR-07 | **Làm tròn:** tính bằng `Decimal` với độ chính xác đầy đủ; `V` làm tròn theo `vnd_rounding` của sản phẩm (mặc định Floor1); ngoại tệ theo đơn vị nhỏ nhất ISO 4217; số hiển thị phí ẩn làm tròn tới 1.000đ kèm dấu "~" |
| BR-08 | **Chuẩn hóa so sánh:** SEND luôn so trên cùng `P = A` (xem §3.2) |
| BR-09 | **Hạn mức:** số tiền ngoài `[min, max]` một lần thì `eligible=false`, `ineligible_reason = BELOW_MIN | ABOVE_MAX` |
| BR-10 | **ETA:** theo §3.10; ngày lễ lấy từ bảng `holidays` |
| BR-11 | **Markup âm:** nếu `R > M` thì hiển thị là lợi ("tốt hơn thị trường x%"), không gọi là phí |
| BR-12 | **Cảnh báo:** điều kiện đúng và `armed=true` thì gửi, đặt `armed=false`. Chỉ `re-arm` khi điều kiện sai với vùng đệm 0,1% (ví dụ ngưỡng ≥ 172 thì re-arm khi M < 171,828). Chế độ RECURRING có cooldown 24 giờ. Không gửi trong khung giờ im lặng: dời tới cuối khung và đánh giá lại |
| BR-13 | **Nhãn xu hướng:** theo §3.8; luôn kèm miễn trừ; không dùng động từ tương lai |
| BR-14 | **Đánh giá:** 1 đánh giá/người dùng/nhà cung cấp/30 ngày; chỉ số tổng hợp khi n ≥ 5; huy hiệu "Đã xác minh" khi bằng chứng được duyệt |
| BR-15 | **Kiểm tra lừa đảo:** không lưu nguyên văn số tài khoản/điện thoại người dùng nhập, chỉ lưu HMAC + 4 số cuối; nhãn cộng đồng phải ghi "chưa xác minh" nếu chưa có bằng chứng chính thức; không dùng câu khẳng định "lừa đảo" |
| BR-16 | **Recipient link:** token ≥ 128-bit; TTL mặc định 7 ngày, tối đa 30; không hiển thị số tiền nếu người gửi không chọn |
| BR-17 | **Chia luồng:** tối đa 3 phần; chỉ gợi ý khi lợi ích ≥ max(50.000đ; 0,1% V*); luôn kèm cảnh báo tuân thủ |
| BR-18 | **Lưu trữ:** log so sánh ẩn danh và audit log giữ trong suốt thời gian đồ án; raw payload thu thập lưu 30 ngày; dữ liệu cá nhân của người thử nghiệm bị xóa sau khi bảo vệ |
| BR-19 | **Maker–checker:** tỷ giá/phí nhập tay lệch > 5% so với M hoặc phí thay đổi > 50% so với phiên bản trước thì cần người thứ 2 duyệt |
| BR-20 | **Click-out:** không truyền dữ liệu cá nhân sang nhà cung cấp; chỉ truyền `cid` (comparison_id); tham số affiliate là HPT |
| BR-21 | **Báo sai giá:** ≥ 3 báo cáo/1 giờ/sản phẩm (khác session) thì gắn `under_review`, kết quả vẫn hiển thị nhưng có nhãn "Đang kiểm tra lại" |
| BR-22 | **Nội dung cộng đồng:** chặn hoặc giữ bài chứa số tài khoản/số điện thoại kèm từ khóa đổi tiền ("đổi yên", "chuyển tay", "tỷ giá cao hơn ngân hàng"…), danh sách từ khóa do Admin cấu hình |

---

## 6. Mô hình dữ liệu

### 6.1 ERD (lõi P1–P2)

```mermaid
erDiagram
  CORRIDOR ||--o{ PRODUCT : has
  PROVIDER ||--o{ PRODUCT : offers
  PROVIDER ||--o{ LICENSE : holds
  PRODUCT ||--o{ FEE_SCHEDULE : "versioned"
  FEE_SCHEDULE ||--|{ FEE_TIER : contains
  PRODUCT ||--o{ PROVIDER_RATE : "time series"
  PRODUCT }o--o{ PROMO : "applies"
  CORRIDOR ||--o{ MID_RATE : "time series"
  COMPARISON ||--o{ CLICK_OUT : produces
  PRODUCT ||--o{ CLICK_OUT : targets
  USER ||--o{ AUTH_IDENTITY : has
  USER ||--o{ NOTIFICATION_CHANNEL : links
  USER ||--o{ ALERT : sets
  ALERT ||--o{ ALERT_EVENT : fires
  USER ||--o{ REMINDER : sets
  NOTIFICATION_CHANNEL ||--o{ NOTIFICATION : delivers
```

### 6.2 Bảng chính

| Bảng | Cột chính | Ghi chú |
|---|---|---|
| `corridors` | `id`, `code` (`JP-VN-JPY-VND`), `source_country`, `source_currency`, `target_currency`, `status`, `default_amount` | |
| `providers` | `id` (ULID), `slug`, `name`, `legal_name`, `logo_url`, `website`, `vi_support` (jsonb: kênh, giờ), `status` | |
| `licenses` | `id`, `provider_id`, `country`, `regulator`, `license_type`, `license_no`, `status` (`VERIFIED/PENDING/REVOKED/EXPIRED`), `verified_at`, `verified_by`, `expires_at`, `source_url`, `evidence_key` | |
| `products` | `id`, `provider_id`, `corridor_id`, `pay_in_method`, `payout_method`, `payout_partner`, `fee_mode`, `limit_basis`, `min_amount`, `max_amount`, `daily_limit`, `monthly_limit`, `schedule` (jsonb cho ETA), `cash_payin_info` (jsonb), `vnd_rounding`, `website_url`, `status`, `under_review` | Mọi cột tiền dùng kiểu `numeric(20,6)` |
| `fee_schedules` | `id`, `product_id`, `version`, `valid_from`, `valid_to`, `created_by`, `approved_by` | |
| `fee_tiers` | `fee_schedule_id`, `min_amount`, `max_amount`, `fixed`, `pct`, `min_fee`, `max_fee`, `basis`, `payout_fee_vnd` | |
| `provider_rates` | `product_id`, `captured_at`, `amount_min`, `rate`, `source`, `status` (`PUBLISHED/QUARANTINED/REJECTED`), `raw_ref` | Index `(product_id, captured_at DESC)` |
| `mid_rates` | `pair`, `captured_at`, `rate`, `source` | Index `(pair, captured_at)`; materialized view `mid_rates_1d` |
| `best_quote_snapshots` | `corridor_id`, `captured_at`, `amount`, `product_id`, `receive_vnd`, `rate` | Mỗi giờ |
| `holidays` | `country`, `date`, `name`, `bank_closed` | |
| `promos` | `id`, `provider_id`, `product_ids[]`, `kind`, `value`, `code`, `new_customer_only`, `min_amount`, `max_amount`, `starts_at`, `ends_at`, `terms`, `source_url`, `status` | |
| `comparisons` | `id` (ULID), `corridor_id`, `mode`, `amount`, `filters` (jsonb), `apply_promos`, `session_hash`, `created_at` | Không lưu IP thô |
| `click_outs` | `id`, `comparison_id`, `product_id`, `rank`, `session_hash`, `created_at` | |
| `price_reports` | `id`, `product_id`, `reason`, `observed_rate`, `observed_fee`, `evidence_key`, `session_hash`, `status` | |
| `users` | `id`, `display_name`, `email` (citext, unique, nullable), `role` (`MEMBER/DATA_OPS/ADMIN`), `country_of_residence`, `timezone`, `locale`, `created_at`, `deleted_at` | |
| `auth_identities` | `user_id`, `provider`, `subject`, unique(`provider`, `subject`) | |
| `sessions` | `id`, `data` (jsonb), `expiry_date` | Do `tower-sessions` quản lý | |
| `notification_channels` | `id`, `user_id`, `kind`, `address_enc` (bytea, AES-GCM, khóa từ biến môi trường), `status`, `verified_at` | |
| `alerts` | `id`, `user_id`, `kind`, `pair`, `params` (jsonb), `channel_ids[]`, `mode`, `quiet_hours`, `armed`, `status`, `last_triggered_at` | Index `(pair, status, armed)` |
| `alert_events` | `id`, `alert_id`, `triggered_at`, `snapshot` (jsonb), `notification_id` | |
| `notifications` (outbox) | `id`, `channel_id`, `template`, `payload`, `status`, `attempts`, `next_attempt_at`, `delivered_at`, `error` | |
| `reminders` | `id`, `user_id`, `corridor_id`, `payday`, `amount`, `window_days`, `send_hour_local`, `channel_ids[]`, `last_completed_period` | |
| `reviews`, `review_proofs`, `review_votes` | (HPT) | |
| `guides` | (P3) `slug`, `provider_id`, `country`, `title`, `body_md`, `reviewed_at` | |
| `doc_rules` | (HPT) | |
| `licensed_entities` | (P3) `name`, `name_normalized`, `country`, `regulator`, `license_no` — index `pg_trgm`; `scam_entities`, `scam_reports` là HPT | |
| `cmy_questions`, `cmy_answers`, `cmy_votes` | (HPT) | |
| `recipient_links` | (P3) `token_hash`, `user_id`, `product_id`, `submitted_at`, `expected_vnd?`, `recipient_label?`, `expires_at`, `received_at`, `revoked_at` | |
| `transfers`, `dependents`, `tax_rules`, `tax_deadlines` | (HPT) | |
| `audit_logs` | `id`, `actor_id`, `action`, `entity`, `entity_id`, `before`, `after`, `created_at` | Quản trị dùng chung bảng `users` (cột `role`) |

### 6.3 Ánh xạ kiểu Rust ↔ CSDL
- `Decimal` ↔ `numeric` (feature `sqlx/rust_decimal`).
- `Ulid` ↔ `uuid` (lưu dạng UUID 128-bit, hiển thị dạng ULID).
- Enum ↔ Postgres `enum` hoặc `text` + `CHECK`, map bằng `#[derive(sqlx::Type)]`.
- `OffsetDateTime` ↔ `timestamptz`; luôn lưu UTC.

---

## 7. Giao diện bên ngoài

### 7.1 Giao diện người dùng
- Trang render ở server bằng Askama (SEO tốt, nhẹ cho điện thoại yếu); htmx thay từng phần trang (danh sách kết quả, bộ lọc, form cảnh báo); uPlot vẽ biểu đồ từ `GET /api/v1/rates/mid/history`.
- Trang chính: `/` (so sánh), `/nha-cung-cap/{slug}`, `/bieu-do/{pair}`, `/cong-cu/{gop-don|chia-luong|quy-doi-luong}`, `/tai-khoan/canh-bao`, `/c/{comparison_id}` (mở lại so sánh), `/r/{token}` (người nhận), `/admin/*`.
- Mọi trang có chân trang *"Dự án học thuật — số liệu mang tính tham khảo"*.

### 7.2 Nguồn dữ liệu
| Giao diện | Giao thức | Ghi chú |
|---|---|---|
| Nguồn tỷ giá miễn phí (chính) | HTTPS/JSON | Kéo mỗi 60 phút; có endpoint lịch sử để backfill [CẦN XÁC NHẬN nguồn cụ thể] |
| Tỷ giá Vietcombank (dự phòng) | HTTPS/XML công khai | M ≈ (mua chuyển khoản + bán)/2, gắn nhãn "tham chiếu" |
| Dữ liệu nhà cung cấp | Nhập tay qua `/admin`; 1 adapter tự động (nếu có nguồn phù hợp); adapter mô phỏng | |
| Danh sách giấy phép | Nhập tay từ danh sách công bố của cơ quan quản lý | |

### 7.3 Kênh nhắn tin
| Kênh | Mức | Cơ chế | Liên kết tài khoản | Ghi chú |
|---|---|---|---|---|
| Telegram | P2 | Bot API `sendMessage` | `/start <token>` | Miễn phí |
| Email | P2 | SMTP (`lettre`) qua dịch vụ free tier | Email đăng nhập đã xác minh | Giới hạn vài trăm email/ngày |
| LINE, Zalo, Messenger | HPT | Messaging API / OA-ZNS / Send API | Follow event, `ref` | Cần tài khoản doanh nghiệp, phí gửi tin hoặc duyệt app |

### 7.4 Giao diện API
Xem [04-API.md](04-API.md) và [openapi.yaml](openapi.yaml). Các đường dẫn `/v1/...` trong tài liệu này là tương đối với base `/api` (đường dẫn đầy đủ: `/api/v1/...`).

---

## 8. Yêu cầu phi chức năng

Mục tiêu đặt theo quy mô đồ án (1 máy chủ nhỏ, vài chục người dùng thử nghiệm).

| Mã | Nhóm | Yêu cầu | Cách đo |
|---|---|---|---|
| NFR-01 | Hiệu năng | `POST /api/v1/quotes/compare` p95 ≤ 200 ms ở 50 request/giây trên máy 1 vCPU/1 GB | `oha` |
| NFR-02 | Hiệu năng | Engine so sánh 30 sản phẩm ≤ 1 ms; chia luồng (N = 400, 40 sản phẩm, K = 3) ≤ 100 ms | `criterion` |
| NFR-03 | Hiệu năng | Trang so sánh: Lighthouse mobile Performance ≥ 85; tổng JS ≤ 100 KB (gzip) | Lighthouse |
| NFR-04 | Sẵn sàng | Bản triển khai hoạt động trong giai đoạn thử nghiệm và bảo vệ; có phương án chạy cục bộ bằng `docker compose` | Uptime monitor miễn phí |
| NFR-05 | Độ tươi dữ liệu | M cập nhật ≤ 36 giờ; dữ liệu nhà cung cấp ≤ 72 giờ (BR-05, BR-06) | Trang admin |
| NFR-06 | Độ chính xác | Sai lệch V so với máy tính phí công khai của nhà cung cấp ≤ 0,5% trên ≥ 20 mẫu | Bảng đo tuần 15 |
| NFR-07 | Đúng đắn | 100% golden test §3.4 và property test §3.2 xanh; chia luồng trùng kết quả vét cạn trên 100% bộ test nhỏ | CI |
| NFR-08 | Bảo mật | HTTPS; cookie `Secure/HttpOnly/SameSite`; CSRF token; truy vấn tham số hóa; rate limit | Checklist OWASP Top 10 |
| NFR-09 | Bảo mật | `#![forbid(unsafe_code)]`; `cargo audit` không có lỗ hổng mức cao | CI |
| NFR-10 | Quyền riêng tư | So sánh không cần đăng nhập, không cookie theo dõi bên thứ ba; chỉ lưu email/Telegram chat id | Review |
| NFR-11 | Bảo trì | Độ phủ test ≥ 80% cho `quote-engine`, `eta`, `insights`; `clippy -D warnings` sạch | `cargo llvm-cov`, CI |
| NFR-12 | Khả dụng | Điểm SUS ≥ 70 với 5–10 người dùng thử; cỡ chữ ≥ 16px, vùng chạm ≥ 44px | Khảo sát |
| NFR-13 | Rate limit | 60 request/phút/IP cho so sánh, công cụ và request ghi; 600 request/phút/IP cho GET; trả 429 kèm `Retry-After` | Middleware trong bộ nhớ, cửa sổ cố định 1 phút; IP lấy từ `CF-Connecting-IP` khi `TRUST_PROXY=true` |
| NFR-14 | Triển khai | Một lệnh `docker compose up` dựng toàn bộ hệ thống kèm dữ liệu mẫu (`seed/`) | Kiểm tra trên máy sạch |

---

## 9. Bảo mật & quyền riêng tư

| Chủ đề | Biện pháp |
|---|---|
| Xác thực | Google OAuth2 + PKCE; OTP email có giới hạn tần suất; phiên server-side trong Postgres |
| Phân quyền | Thành viên chỉ truy cập dữ liệu của mình (lọc theo `user_id` ở mọi truy vấn); `/admin` yêu cầu `role ∈ {ADMIN, DATA_OPS}` |
| CSRF/CORS | Cùng origin, không bật CORS; CSRF token cho mọi request ghi |
| Webhook Telegram | Secret token header; bỏ qua cập nhật không hợp lệ |
| Đầu vào/đầu ra | Kiểm tra bằng `garde`; sqlx tham số hóa; Askama tự escape HTML |
| Bí mật | File `.env` (không commit) và biến môi trường trên máy chủ; khóa mã hóa trường nhạy cảm đặt trong biến môi trường |
| Dữ liệu cá nhân | Xin đồng ý khi thử nghiệm; nút xóa tài khoản (FR-AUTH-005); xóa toàn bộ sau khi bảo vệ |
| Ghi log | `tracing` dạng JSON; che email, token, chat id |

---

## 10. Kiến trúc triển khai

| Thành phần | Cấu hình | Ghi chú |
|---|---|---|
| `wischeck` (1 binary: HTML + `/api/v1` + job nền) | 1 container, 1 vCPU/1 GB (đủ dùng) | Docker multi-stage (`cargo-chef`), image distroless khoảng 30 MB |
| PostgreSQL 16 | Container cùng VM, hoặc free tier Neon/Supabase | Sao lưu `pg_dump` hằng ngày vào thư mục/Drive |
| Reverse proxy + HTTPS | Caddy (tự cấp chứng chỉ Let's Encrypt) hoặc HTTPS của nền tảng | |
| CI/CD | GitHub Actions: fmt → clippy → test (Postgres service container) → build image → deploy | |

**Job nền (chạy trong cùng tiến trình):**

| Job | Lịch | Mức |
|---|---|---|
| `fx.poll` | Mỗi 60 phút | P1 |
| `ingest.<source>` (adapter tự động / mô phỏng) | Mỗi 60 phút / theo kịch bản demo | P1 |
| `quote.best_snapshot` | Mỗi 1 giờ | P1 (S) |
| `alerts.evaluate` | Khi có sự kiện `RateUpdated` | P2 |
| `notify.dispatch` (outbox trong bảng `notifications`) | Mỗi 10 giây | P2 |
| `reminders.tick` | Mỗi 1 giờ | P3 |
| `promos.expire` | Mỗi 1 giờ | P3 |

---

## 11. Ma trận truy vết

| Tính năng | Mức | Use case (URD) | Yêu cầu chức năng (SRS) | BR | API (04-API) |
|---|---|---|---|---|---|
| F01 | P1 | UC-01, 02, 06, 07 | FR-CAL-001…011 | 01–09, 11, 20, 21 | `POST /v1/quotes/compare`, `GET /v1/comparisons/{id}`, `GET /v1/out/{product_id}`, `POST /v1/price-reports` |
| F02 | P1 | UC-03 | FR-FLT-001…006 | 10 | (tham số của compare) |
| F03 | P1 | UC-04 | FR-RATE-001…004, 006 | 05 | `GET /v1/rates/mid`, `GET /v1/rates/mid/history` |
| F04 | P2 | UC-09 | FR-RATE-005 | 13 | `GET /v1/rates/trend` |
| F05 | P2 | UC-12 | FR-ALR-001…006 | 12 | `/v1/me/alerts*` |
| F06 | P3 | UC-13 | FR-PRM-001…004 | 04 | `GET /v1/promos`, `POST /v1/promos/{id}/feedback` |
| F07 | P3 | UC-14 | FR-RMD-001…003 | — | `/v1/me/reminders*`, `GET /v1/insights/send-day` |
| F08 | HPT | UC-18, 19 | FR-REV-001…006 | 14, 18 | `/v1/providers/{slug}/reviews`, `/v1/reviews/*` |
| F09 | P3 | UC-20 | FR-GUI-001…003 | — | `GET /v1/guides*` |
| F10 | P1 | UC-05, 08 | FR-LIC-001…005, FR-ADM-* | 02 | `GET /v1/providers*`, `/admin/v1/*` |
| F11 | P2 | UC-15 | FR-TOOL-001 | — | `POST /v1/tools/batch-vs-single` |
| F12 | P2 | UC-24 | FR-TOOL-002 | 17 | `POST /v1/tools/split-transfer` |
| F13 | P2 | UC-16 | FR-CARD-001…004 | — | `POST /v1/quote-cards` |
| F14 | P3 | UC-25, 26 | FR-RCV-001…004 | 16 | `/v1/me/recipient-links*`, `/v1/r/{token}*` |
| F15 | HPT | UC-27 | FR-TAX-001…005 | — | `/v1/me/transfers*`, `/v1/me/dependents*`, `/v1/me/tax/*` |
| F16 | HPT | UC-21 | FR-DOC-001…002 | — | `POST /v1/checks/documents` |
| F18 | P3 | UC-22 | FR-SCM-001…005 | 15 | `POST /v1/checks/scam`, `POST /v1/scam-reports` |
| F20 | P2 | UC-17 | FR-TOOL-003 | — | `POST /v1/tools/salary-convert` |
| F21 | HPT | UC-23 | FR-CMY-001…003 | 22 | `/v1/community/*` |
| AUTH | P2 | UC-10 | FR-AUTH-001…005 | — | `/v1/auth/*`, `/v1/me` |
| NTF | P2 | UC-11 | FR-NTF-001…007 | — | `/v1/me/channels*`, `/v1/webhooks/*` |
| DATA | P1 | UC-08 | FR-ING-001…006 | 19 | (worker nội bộ), `/admin/v1/ingest/*` |
| Cổng đối tác | HPT | UC-30 | FR-PTL-001…005 | 19 | `/v1/partner-portal/*` |

---

## 12. Chiến lược kiểm thử (tóm tắt)

| Mức | Công cụ | Phạm vi |
|---|---|---|
| Unit + property | `cargo nextest`, `proptest` | `quote-engine` (bất biến §3.2; số tiền tăng thì V không giảm trong cùng bậc), `eta` (ngày lễ, múi giờ), `insights` |
| Golden/snapshot | `insta` | Bảng §3.4, template tin nhắn, ảnh phiếu |
| Đối chứng thuật toán | Vét cạn | F12: DP trùng kết quả vét cạn với số tiền nhỏ (N ≤ 40, ≤ 6 sản phẩm) |
| Tích hợp | `#[sqlx::test]` (Postgres thật trong CI), `wiremock` cho nguồn tỷ giá và Telegram | Repository, job kéo tỷ giá, cảnh báo end-to-end |
| Hợp đồng API | Spec `utoipa` khớp `openapi.yaml`; `schemathesis` (tùy chọn) | `/api/v1` |
| Giao diện | Kiểm thử thủ công theo kịch bản; Playwright cho 1–2 luồng chính (tùy chọn) | So sánh → lọc → chi tiết; đặt cảnh báo |
| Hiệu năng | `criterion`, `oha` | NFR-01, NFR-02 |
| Bảo mật | `cargo audit`, checklist OWASP Top 10 | NFR-08, NFR-09 |
| Người dùng | Thử nghiệm 5 nhiệm vụ + bảng hỏi SUS | NFR-12 |

---

## 13. Phụ lục — Danh mục enum

| Enum | Giá trị |
|---|---|
| `PayInMethod` | `BANK_TRANSFER`, `DEBIT_CARD`, `CREDIT_CARD`, `CONVENIENCE_STORE`, `ATM_CASH`, `LOCAL_EWALLET` |
| `PayoutMethod` | `VN_BANK_ACCOUNT`, `MOMO`, `ZALOPAY`, `OTHER_EWALLET`, `CASH_PICKUP`, `HOME_DELIVERY` |
| `SpeedClass` | `INSTANT`, `SAME_DAY`, `ONE_TO_THREE_DAYS` |
| `FeeMode` | `DEDUCTED`, `ON_TOP` |
| `RateSource` | `PARTNER_FEED` (HPT), `PUBLIC_API`, `SCRAPE`, `MANUAL`, `SIMULATED` (chỉ chế độ demo) |
| `Freshness` | `FRESH`, `STALE` |
| `IneligibleReason` | `BELOW_MIN`, `ABOVE_MAX`, `STALE_EXCLUDED`, `NO_RATE` |
| `TrendLabel` | `VERY_GOOD`, `GOOD`, `NEUTRAL`, `POOR`, `VERY_POOR` |
| `AlertKind` | `MID_RATE_ABOVE`, `MID_RATE_BELOW`, `RECEIVE_AMOUNT_ABOVE`, `CHANGE_PCT_24H`, `TREND_VERY_GOOD` |
| `ChannelKind` | `TELEGRAM`, `LINE`, `ZALO`, `MESSENGER`, `EMAIL` |
| `PromoKind` | `FEE_WAIVER`, `RATE_BOOST_ABS`, `RATE_BOOST_PCT`, `FIXED_BONUS_VND`, `CASHBACK` |
| `ScamVerdict` | `LICENSED`, `NOT_FOUND`, `WARNING_OFFICIAL`, `WARNING_COMMUNITY` |
| `Market` | `JP`, `KR`, `TW`, `WEST` |
