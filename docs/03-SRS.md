# WISCHECK — ĐẶC TẢ YÊU CẦU PHẦN MỀM (SRS)

| Thuộc tính | Giá trị |
|---|---|
| Phiên bản | 1.2 (đồ án hết môn) |
| Ngày | 25/12/2026, đối chiếu với bản `v0.6.0` |
| Chuẩn tham chiếu | Cấu trúc theo ISO/IEC/IEEE 29148 (kế thừa IEEE 830) |
| Nền tảng | Rust (axum, sqlx, tokio, Askama + htmx), PostgreSQL ≥ 14 — 1 binary, 1 CSDL |
| Tài liệu liên quan | [01-ke-hoach-phat-trien.md](01-ke-hoach-phat-trien.md) · [02-URD.md](02-URD.md) · [04-API.md](04-API.md) · [openapi.yaml](openapi.yaml) |

---

## 1. Giới thiệu

### 1.1 Mục đích
SRS đặc tả **hệ thống phải làm gì và đạt chất lượng ra sao** để đáp ứng URD. Người đọc chính: nhóm sinh viên thực hiện, giảng viên hướng dẫn và hội đồng đánh giá.

### 1.2 Phạm vi hệ thống
Wischeck là **một web app duy nhất** thuộc đồ án hết môn. Không có app native, không có API công khai cho bên thứ ba. Toàn bộ hệ thống là **một binary Rust** (`wischeck`) cùng **một CSDL PostgreSQL**:
- **Giao diện:** trang HTML render ở server bằng Askama; tương tác bằng htmx; biểu đồ là SVG tự vẽ. Gồm trang người dùng, trang cho người nhận và trang quản trị.
- **JSON API `/api/v1`:** cùng gọi lớp service với giao diện; dùng cho biểu đồ, kiểm thử tự động và được mô tả trong [openapi.yaml](openapi.yaml).
- **Job nền** (`tokio::time::interval`, chạy trong cùng tiến trình): kéo tỷ giá thị trường và giá các hãng, đánh giá cảnh báo, nhắc nhở, gửi thông báo Telegram/Email.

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
- Cột **TT** (tình trạng tại `v0.6.0`): **✓** đã làm · **◐** làm một phần, phần thiếu ghi ngay trong dòng · **✗** chưa làm. Các nhóm HPT không có cột này vì nằm ngoài phạm vi đồ án.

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
  JOBS -- mỗi 60 phút --> FXP[Tỷ giá thị trường<br/>và tỷ giá Vietcombank]
  JOBS -- mỗi 60 phút --> PROV[API và trang công khai<br/>của nhà cung cấp]
  JOBS -- gửi tin --> CH[Telegram / Email]
  CH -- webhook Telegram --> APP
  APP -- click-out 302 --> SITE[Website nhà cung cấp]
```

### 2.2 Lớp người dùng
Như URD §2.1. Trong đồ án triển khai: Guest, Member, Recipient, Data Ops, Admin, System. Moderator và Partner thuộc HPT.

### 2.3 Môi trường vận hành
- Trình duyệt: Chrome Android (2 bản mới nhất), Safari iOS ≥ 15, WebView/in-app browser của Zalo, LINE, Messenger, Facebook; trình duyệt máy tính hiện đại.
- Máy chủ: 1 VM Linux x86_64 (Ubuntu 24.04) thuộc credit sinh viên, chạy sau Cloudflare Tunnel; Rust stable (ghi trong `rust-toolchain.toml`). Chạy cục bộ bằng `cargo run` hoặc `docker compose`.

### 2.4 Ràng buộc thiết kế & triển khai
| Mã | Ràng buộc |
|---|---|
| CON-01 | Rust stable cho toàn bộ phía server; giao diện render bằng Askama. JS chỉ gồm htmx (tự phục vụ) và một ít mã viết tay, không có bước build JS. Không dùng Service Worker, Web Push, Geolocation API hay chế độ offline |
| CON-02 | Mọi phép tính tiền và tỷ giá dùng `rust_decimal::Decimal`. Toàn workspace bật `clippy::float_arithmetic = "deny"` |
| CON-03 | Các crate nghiệp vụ (`domain`, `quote-engine`, `eta`, `insights`) không được phụ thuộc vào IO (tokio, sqlx, reqwest) |
| CON-04 | API trao đổi số tiền và tỷ giá dưới dạng **chuỗi thập phân** (ví dụ `"100000"`, `"171.30"`), không dùng số JSON |
| CON-05 | [openapi.yaml](openapi.yaml) viết tay; mỗi khi đổi API phải sửa file này trong cùng commit. Chưa có bước CI tự kiểm tra |
| CON-06 | Chi phí vận hành ≈ 0đ: chỉ dùng dịch vụ miễn phí/free tier; không dùng Redis, message broker hay object storage. Dữ liệu cá nhân chỉ gồm email và Telegram chat id của người thử nghiệm, xóa sau khi bảo vệ |

### 2.5 Giả định & phụ thuộc
- Có nguồn tỷ giá miễn phí bao gồm VND, cập nhật ít nhất hằng ngày, có dữ liệu lịch sử để nạp ngược.
- Có đủ nhà cung cấp công bố phí và tỷ giá trên trang công khai mà điều khoản cho phép đọc tự động. Phần còn lại nhập tay trong `/admin`.
- Telegram Bot API và dịch vụ email free tier đủ cho quy mô thử nghiệm.

---

## 3. Mô hình tính toán (Quote Engine)

> Crate `quote-engine`, thuần Rust, không IO. Mọi hàm là hàm thuần: nhận `CompareInput` cùng dữ liệu sản phẩm (`ProductSnapshot`) và trả danh sách `Quote`.

### 3.1 Dữ liệu sản phẩm dùng để tính

```rust
pub struct ProductSnapshot {            // rút gọn; định nghĩa đầy đủ ở crates/domain
    pub product_id: String,
    pub source_currency: Currency,
    pub fee_mode: FeeMode,              // Deducted | OnTop
    pub fees: FeeSchedule,              // các bậc phí + payout_fee_vnd (Fr)
    pub rates: Vec<RateTier>,           // tỷ giá có thể thay đổi theo số tiền; ít nhất 1 bậc
    pub limits: Limits,                 // min/max mỗi lần, áp dụng trên C
    pub vnd_rounding: VndRounding,      // Floor1 | Floor1000 | Round1000
    pub promos: Vec<Promo>,             // ưu đãi đang hiệu lực
    // … thông tin nhà cung cấp, phương thức nộp/nhận
}

pub struct FeeTier {
    pub min_amount: Decimal, pub max_amount: Option<Decimal>,
    pub fixed: Decimal, pub pct: Decimal,               // pct dạng 0.005 = 0,5%
    pub min_fee: Option<Decimal>, pub max_fee: Option<Decimal>,
}
```

`F(x) = clamp(fixed + pct × x, min_fee, max_fee)`, với bậc được chọn theo `x` nằm trong `[min_amount, max_amount)`.

### 3.2 Chế độ SEND — người dùng nhập số tiền bỏ ra `A`

**Chuẩn hóa (BR-08):** mọi sản phẩm được tính trên **cùng tổng số tiền bỏ ra** `P = A`.

| fee_mode | Cách tìm `C` | Ghi chú |
|---|---|---|
| `Deducted` (trừ vào tiền gửi) | `C = A − F(A)` | Phí tính trên `A` |
| `OnTop` (cộng thêm) | Tìm `C` sao cho `C + F(C) = A` | Với từng bậc phí, tìm nhị phân `C` lớn nhất (bội của đơn vị nhỏ nhất: JPY/KRW 1; CNY/USD/TWD 0,01) sao cho `C + F(C) ≤ A`; lấy `C` lớn nhất trong các bậc. Cách này đúng cả khi có min/max fee |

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

**Điều kiện hợp lệ:** `limits.min ≤ C ≤ limits.max`. Nếu không thỏa, hoặc không có bậc phí/tỷ giá phù hợp, thì `eligible = false` kèm `ineligible_reason` (§13).

### 3.3 Chế độ RECEIVE — người dùng nhập số VND mong muốn `T`

```
P = số tiền nhỏ nhất (bội của đơn vị nhỏ nhất) sao cho V(P) ≥ T,   với V(·) là hàm SEND ở §3.2
```
Tìm cận trên bằng cách nhân đôi, rồi tìm nhị phân. Dùng lại đúng hàm SEND nên hai chế độ luôn khớp nhau, kể cả khi `C` làm đổi bậc phí hoặc bậc tỷ giá. Vì đơn vị ngoại tệ là rời rạc, `V` có thể nhỉnh hơn `T` một chút.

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
| `FeeWaiver` | `F(x) := max(0, F(x) − value)`; `value = 0` nghĩa là miễn toàn bộ phí |
| `RateBoostAbs` | `R := R + value` (VND/đơn vị) |
| `RateBoostPct` | `R := R × (1 + value)` |
| `FixedBonusVnd` | `V := V + value` |
| `Cashback` | Không cộng vào `V`; chỉ hiển thị ở trang ưu đãi |

Mỗi sản phẩm chỉ áp dụng **1** ưu đãi, chọn ưu đãi cho `V` lớn nhất (SEND) hoặc `P` nhỏ nhất (RECEIVE).

### 3.6 Gộp đơn và gửi lẻ (F11)
Input: tổng `T` (ngoại tệ) và danh sách số lần gửi `n`. Trang web nhận số tháng `k` (1–24) và so `n ∈ {k, k/2, k/3, k/6, 1}`; API nhận tối đa 12 giá trị `n`, mặc định `[12, 6, 4]`. Phương án đầu tiên là mốc để tính phần tiết kiệm.
```
for n in options:
    a = T / n
    best = argmax_p V_p(a)  (chế độ SEND, không áp ưu đãi người mới)
    total_cost(n) = n × TC_best(a)
saving(n) = total_cost(n₁) − total_cost(n)          // n₁: phương án đầu tiên
```

### 3.7 Tối ưu chia luồng (F12)
Bài toán: chọn tối đa `K ≤ 3` phần `(p_i, x_i)` (một sản phẩm có thể xuất hiện ≥ 2 lần nếu hạn mức cho phép, tính là các giao dịch riêng) sao cho `Σ x_i = A`, `x_i` thỏa hạn mức, cực đại `Σ V_{p_i}(x_i)`.

Thuật toán (quy hoạch động trên lưới rời rạc; `best(b)` là thực nhận lớn nhất khi gửi `b` bước trong một giao dịch, tính trước cho mọi `b`):
```
best[b] = max over p ( V_p(b·s) ),  với V_p hợp lệ
step s = max(unit_min(currency), ceil(A / 400))        // ≤ 400 điểm lưới
g[k][a] = tổng V lớn nhất khi dùng đúng k phần cho tổng a·s
g[0][0] = 0
for k in 1..=K:
  for a in 0..=A/s:
    g[k][a] = max over 1 ≤ b ≤ a ( g[k-1][a-b] + best[b] )
Kết quả: max_k g[k][A/s]; truy vết để lấy phương án. Phần dư A − N·s được cộng vào phần cho tổng lớn nhất.
```
Độ phức tạp: `O(|P| · N + K · N²)` với `N ≤ 400`, `K ≤ 3`. Gọi thật với 2.000.000 JPY trên máy chủ mất 17 ms (23/12/2026, đo một lần). Kết quả không cache.

Chỉ trả phương án chia khi `gain ≥ max(50.000đ, 0,1% × V*)` (BR-17). Trả phương án gửi 1 lần và phương án tốt nhất cho từng số phần 2, 3. Ưu đãi không được tính vào.

### 3.8 Nhãn xu hướng (F04) — crate `insights`
```
series = giá đóng cửa ngày của M (bản ghi cuối mỗi ngày, giờ VN) trong 30 (hoặc 90) ngày, không tính hôm nay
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
- `delta_vs_yesterday = V_best(today, A) − V_best(yesterday, A)`, với `V_best` là thực nhận lớn nhất trên hành lang. Giá của hôm qua được ước lượng: `V_best(yesterday) ≈ V_best(today) × M_24h_trước / M_now`.
- Cửa sổ gợi ý = `[payday_adjusted, payday_adjusted + window_days]`, với `payday_adjusted` lùi về ngày làm việc trước đó nếu rơi vào cuối tuần hoặc ngày lễ của nước gửi. Ngày 29–31 ở tháng thiếu ngày thì lấy ngày cuối tháng.
- Hệ thống không dự báo tương lai.

### 3.10 ETA (crate `eta`)
Input: `submitted_at` (UTC), lịch xử lý của sản phẩm (`products.schedule`), lịch lễ của nước gửi và VN.

| Trường của `ProductSchedule` | Ý nghĩa |
|---|---|
| `source_tz` | Múi giờ nước gửi |
| `cutoff_local`, `processing_start_local` | Giờ chốt nhận lệnh (có thể không có) và giờ bắt đầu xử lý của ngày kế tiếp |
| `operates_weekend_source`, `operates_weekend_payout` | Có xử lý cuối tuần/ngày lễ ở nước gửi, ở Việt Nam hay không |
| `payout_open_vn`, `payout_close_vn` | Khung giờ giải ngân ở Việt Nam |
| `processing_minutes_p50`, `processing_minutes_p90` | Thời gian xử lý thường gặp và chậm |

```
1. Quy đổi submitted_at sang giờ địa phương nước gửi.
2. Nếu sau giờ chốt hoặc rơi vào ngày nghỉ (và không xử lý cuối tuần) → dời tới đầu ngày làm việc kế tiếp của nước gửi.
3. t1 = t0 + processing_minutes_p50 ; t2 = t0 + processing_minutes_p90
4. Nếu phía VN không giải ngân cuối tuần/ngày lễ/ngoài giờ và t1 hoặc t2 rơi vào đó → dời tới giờ mở cửa kế tiếp.
5. Trả { earliest: t1, latest: t2, delayed_by_holiday, explanation, speed_class }.
```
- `explanation ∈ {NORMAL, AFTER_CUTOFF, SOURCE_NON_BUSINESS_DAY, PAYOUT_NEXT_BUSINESS_DAY}`, mỗi giá trị có một câu tiếng Việt.
- `speed_class`: `INSTANT` nếu `t2 − submitted ≤ 15 phút`; `SAME_DAY` nếu `t2` cùng ngày với lúc gửi theo giờ VN; còn lại là `ONE_TO_THREE_DAYS`. **Hệ quả đã biết:** khoản gửi buổi tối, về sau nửa đêm, bị xếp vào "1–3 ngày" dù chỉ mất vài giờ.
- Lịch xử lý của hãng thật đang dùng [CẦN XÁC NHẬN bằng giao dịch thật hoặc hỏi hãng]:

| Kênh | Cuối tuần, ngày lễ | p50 – p90 | Căn cứ |
|---|---|---|---|
| Wise (JP, CN) | Chạy | nửa thời gian tối đa – thời gian tối đa | API của Wise trả thời gian tối đa |
| Cross | Chạy | 1 – 5 phút | Trang ghi về tài khoản trong 1 phút |
| DCOM, E9pay vào tài khoản | Chạy | 30 – 120 phút | Hãng ghi hoạt động hằng ngày, không ghi giờ cụ thể: ước tính |
| DCOM, E9pay nhận tiền mặt | Nghỉ; giải ngân 8:00–17:00 giờ VN | 30 – 120 phút | Theo giờ quầy ngân hàng: ước tính |
| Brastel | Nghỉ; chốt 15:00 giờ Nhật; giải ngân 8:00–17:00 giờ VN | 3 – 24 giờ | Hãng không công bố: ước tính thận trọng |

### 3.11 Quy đổi lương & tăng ca (F20)
```
gross = base_hourly × (regular_hours + Σ_k overtime_hours_k × multiplier_k) + bonus
```
Hệ số mặc định trên trang web: tăng ca 1,25; làm đêm 1,5; ngày nghỉ 1,35, theo thông lệ ở Nhật và dùng chung cho mọi tuyến; người dùng sửa được [CẦN XÁC NHẬN giá trị theo luật từng nước]. Chưa có bảng cấu hình theo quốc gia. Kết quả gồm `gross` (ngoại tệ), `gross × M` (VND) và `V_best(gross)`.

---

## 4. Yêu cầu chức năng

### 4.1 CAL — So sánh thực nhận (F01) · P1

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-CAL-001 | Hệ thống cho phép chọn hành lang trong danh sách `corridors.status = ACTIVE` | M | ✓ |
| FR-CAL-002 | Hệ thống nhận `mode ∈ {SEND, RECEIVE}`, `amount` (chuỗi thập phân > 0, ≤ 10⁹), kiểm tra số chữ số thập phân theo loại tiền | M | ✓ |
| FR-CAL-003 | Hệ thống tính `QuoteResult` cho mọi sản phẩm thỏa BR-02 theo §3.2 hoặc §3.3 | M | ✓ |
| FR-CAL-004 | Hệ thống xếp hạng theo BR-01; sản phẩm `eligible=false` xếp cuối, kèm lý do | M | ✓ |
| FR-CAL-005 | Mỗi kết quả gồm: V, P, C, R, M, fee_cost_vnd, fx_markup_vnd, markup_pct, total_cost_pct, delta_vs_best, ETA, nhãn độ tươi, ưu đãi áp dụng, nguồn dữ liệu, thời điểm cập nhật | M | ✓ |
| FR-CAL-006 | Hệ thống sinh câu tóm tắt phí ẩn (template i18n) cho mỗi kết quả | M | ✓ |
| FR-CAL-007 | Kết quả được cache trong bộ nhớ 60 giây theo khóa `(corridor, mode, amount, filters, apply_promos, data_version)`; `data_version` tăng khi có tỷ giá/phí mới hoặc mọi thao tác ghi trong `/admin`. Mỗi lượt so sánh vẫn có `comparison_id` riêng và được ghi lại | M | ✓ |
| FR-CAL-008 | Mỗi lượt so sánh được lưu ẩn danh (`comparisons`), sinh `comparison_id` (UUID) để gắn với click-out và chia sẻ | M | ✓ |
| FR-CAL-009 | Hệ thống cung cấp click-out `GET /out/{product_id}?cid=` (cũng có tại `/api/v1/out/…`) ghi nhận rồi trả 302 tới website nhà cung cấp (`website_url`) | M | ✓ |
| FR-CAL-010 | Người dùng báo sai giá (`price_reports`); ≥ 3 báo cáo/1 giờ/sản phẩm thì tự gắn cờ `under_review` (BR-21) | S | ✓ |
| FR-CAL-011 | Khi người dùng đổi số tiền hoặc bộ lọc, htmx gửi lại yêu cầu (chờ 400 ms sau phím cuối) và chỉ thay phần danh sách kết quả | M | ✓ |
| FR-CAL-012 | Trang so sánh gom kết quả theo hãng: mỗi hãng một thẻ, hạng tính theo hãng. Cách chính là cách lợi nhất, bằng tiền thì lấy cách có ETA sớm hơn; các cách còn lại nằm trong mục mở rộng, mỗi cách có link gửi, phiếu và báo sai giá riêng. API vẫn trả danh sách phẳng theo từng sản phẩm | M | ✓ |

### 4.2 FLT — Bộ lọc & ETA (F02) · P1

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-FLT-001 | Bộ lọc `pay_in[]`: `BANK_TRANSFER, DEBIT_CARD, CREDIT_CARD, CONVENIENCE_STORE, ATM_CASH, LOCAL_EWALLET` | M | ✓ |
| FR-FLT-002 | Bộ lọc `payout[]`: `VN_BANK_ACCOUNT, MOMO, ZALOPAY, OTHER_EWALLET, CASH_PICKUP, HOME_DELIVERY` | M | ✓ |
| FR-FLT-003 | Bộ lọc `speed[]`: `INSTANT` (p90 ≤ 15 phút), `SAME_DAY`, `ONE_TO_THREE_DAYS`, tính theo ETA tại thời điểm truy vấn | M | ✓ |
| FR-FLT-004 | Logic HOẶC trong nhóm, VÀ giữa các nhóm; trả `hidden_count` | M | ✓ |
| FR-FLT-005 | Tính ETA theo §3.10 cho mỗi sản phẩm, trả theo cả giờ nước gửi và giờ VN | M | ✓ |
| FR-FLT-006 | Admin quản lý lịch lễ (`holidays`) cho từng quốc gia; nhập hằng năm, hỗ trợ dán nhiều dòng CSV<br>*Còn thiếu: Đã có lịch JP, VN đến hết 2027; chưa có KR, CN và Tết Nguyên đán* | M | ◐ |
| FR-FLT-007 | Ô lọc nộp/nhận mà không sản phẩm nào của hành lang đang chọn cung cấp thì bị khóa (xám); ô đang được chọn thì không khóa để người dùng bỏ chọn được | M | ✓ |

### 4.3 RATE — Tỷ giá & biểu đồ (F03 · P1, F04 · P2)

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-RATE-001 | Job kéo tỷ giá thị trường mỗi 60 phút: open.er-api.com, lỗi thì dùng ngay currency-api và ghi log cảnh báo; với JPY, CNY lấy thêm tỷ giá thị trường của Wise. `M` là bản ghi mới nhất | M | ✓ |
| FR-RATE-001b | Lệnh `wischeck backfill 90` nạp ngược lịch sử tỷ giá từ currency-api; job hằng giờ tự nạp cho cặp tiền có dưới 20 điểm | M | ✓ |
| FR-RATE-002 | Lưu `mid_rates` (bảng thường, index `(pair, captured_at)`); materialized view `mid_rates_1d` (đóng cửa theo giờ VN), làm mới sau mỗi lần kéo | M | ✓ |
| FR-RATE-003 | API lịch sử: `range ∈ {7d, 30d, 90d}`, `interval ∈ {1h, 1d}`; mặc định 1d (7d dùng 1h nếu nguồn có dữ liệu theo giờ); trả `min`, `max`, `avg`, `points[]` (điểm thiếu là `null`)<br>*Còn thiếu: Chỉ có `1d`; ngày thiếu bị bỏ qua, chưa trả `null`* | M | ◐ |
| FR-RATE-004 | (Tùy chọn) Lớp "tỷ giá kênh tốt nhất" theo thời gian từ `best_quote_snapshots` (lưu mỗi giờ cho số tiền chuẩn của hành lang) | S | ✗ |
| FR-RATE-005 | API nhãn xu hướng theo §3.8 (P2) | M | ✓ |
| FR-RATE-006 | Sau mỗi lượt kéo tỷ giá, job gọi trực tiếp phần đánh giá cảnh báo; không cần kênh sự kiện vì chỉ có một tiến trình | M | ✓ |
| FR-RATE-007 | Lưu tỷ giá mua chuyển khoản của Vietcombank (`bank_rates`) làm mốc "đổi qua ngân hàng", dùng trong 72 giờ. Không trộn vào `mid_rates` | S | ✓ |

### 4.4 LIC — Giấy phép & nhà cung cấp (F10) · P1

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-LIC-001 | Quản lý `licenses` theo nhà cung cấp × quốc gia: cơ quan cấp, loại, số đăng ký, trạng thái, `verified_at`, `verified_by`, link tra cứu, ảnh chụp bằng chứng<br>*Còn thiếu: Chưa có `verified_by` và ảnh bằng chứng* | M | ◐ |
| FR-LIC-002 | (HPT) Job tự động đối chiếu với danh sách công bố của cơ quan quản lý. Trong đồ án: nhập tay và ghi `verified_at` | C | ✗ |
| FR-LIC-003 | Khi trạng thái giấy phép chuyển sang `REVOKED`/`EXPIRED` thì ẩn nhà cung cấp khỏi so sánh trong ≤ 15 phút (vô hiệu cache) | M | ✓ |
| FR-LIC-004 | Trang hồ sơ nhà cung cấp công khai: thông tin, giấy phép, sản phẩm, hạn mức, hỗ trợ tiếng Việt, ưu đãi, hướng dẫn<br>*Còn thiếu: Chưa hiện ưu đãi và hướng dẫn trên hồ sơ* | M | ◐ |
| FR-LIC-005 | Mục "Cách nộp tiền mặt" trên hồ sơ nhà cung cấp: danh sách chuỗi cửa hàng tiện lợi/ATM hỗ trợ, giờ hoạt động, khung giờ miễn phí phí ATM, dạng văn bản do Data Ops nhập (`products.cash_payin_info`). Không dùng bản đồ hay định vị | S | ✓ |

### 4.5 ING — Thu thập dữ liệu · P1

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-ING-001 | Mỗi nguồn có một hàm đọc riêng trong `ingest.rs` hoặc `scrape.rs`, trả về biểu phí, tỷ giá, hạn mức đã chuẩn hóa. Lỗi của một nguồn được ghi log và không ảnh hưởng nguồn khác | M | ✓ |
| FR-ING-002 | Kết quả thu thập qua bước kiểm tra: lệch > 5% so với M, tỷ giá ≤ 0, phí âm, thay đổi phí > 50% so với lần trước → trạng thái `QUARANTINED`, chờ duyệt<br>*Còn thiếu: Đã chặn lệch > 5%; chưa kiểm tra phí đổi > 50%* | M | ◐ |
| FR-ING-003 | Lưu raw payload (gzip, 30 ngày) để truy vết | S | ✗ |
| FR-ING-004 | Dashboard admin: trạng thái từng nguồn, lần chạy thành công gần nhất, tỷ lệ lỗi 24 giờ<br>*Còn thiếu: Đã có bảng độ tươi từng kênh; chưa có tỷ lệ lỗi 24 giờ* | M | ◐ |
| FR-ING-005 | (HPT) Feed của đối tác (JSON/CSV qua HTTPS, SFTP…) được worker **chủ động kéo về** (nguồn `PARTNER_FEED`); không mở endpoint nhận dữ liệu đẩy vào | S | ✗ |
| FR-ING-006 | Chỉ thu thập từ nguồn công khai có điều khoản cho phép; đọc lại `robots.txt` mỗi lượt; các request tới trang của hãng cách nhau ≥ 10 giây; chạy ≤ 1 lần/giờ; User-Agent khai rõ tên bot; bị từ chối (403) thì ngừng, không tìm cách vượt qua | M | ✓ |
| FR-ING-007 | **Chế độ mô phỏng**: 4 nhà cung cấp mẫu Demo A–D và nút "Chạy kịch bản demo" đẩy tỷ giá vượt ngưỡng cảnh báo; chỉ bật khi `DEMO_MODE=true`, dữ liệu gắn `source = SIMULATED`. Tắt `DEMO_MODE` thì nhà cung cấp mẫu bị ẩn | M | ✓ |
| FR-ING-008 | Biểu phí đọc được chỉ tạo phiên bản mới khi khác phiên bản hiện hành; tỷ giá giữ giờ cập nhật gốc của hãng nếu trang có ghi | M | ✓ |

**Nguồn đang dùng tại `v0.6.0`** (đường dẫn cụ thể: [README](../README.md#nguồn-dữ-liệu)):

| Hành lang | Hãng | Dạng dữ liệu | Số sản phẩm (cách nộp × cách nhận) |
|---|---|---|---|
| JP → VN | Wise | API công khai (JSON) | 1 |
| JP → VN | DCOM | Chữ trong HTML | 4 (chuyển khoản, ATM × tài khoản, tiền mặt) |
| JP → VN | Brastel Remit | Chữ trong HTML, đi từ trang chủ | 1 |
| KR → VN | E9pay | JSON trang chủ dùng + HTML | 2 (tài khoản, tiền mặt) |
| KR → VN | Cross | Chữ trong HTML, kèm ưu đãi | 1 |
| CN → VN | Wise | API công khai (JSON) | 1, có điều kiện người gửi |

### 4.6 ADM — Quản trị · P1

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-ADM-001 | Vai trò `ADMIN`, `DATA_OPS` (cột `role` trên `users`); trang `/admin` chỉ cho các vai trò này. Không có 2FA | M | ✓ |
| FR-ADM-002 | CRUD nhà cung cấp, sản phẩm, biểu phí (có phiên bản, `valid_from`), hạn mức, lịch xử lý, link website<br>*Còn thiếu: Biểu phí có hiệu lực ngay khi lưu, chưa đặt được ngày* | M | ◐ |
| FR-ADM-003 | Nhập tỷ giá thủ công; maker–checker nếu lệch > 5% (BR-19) | M | ✓ |
| FR-ADM-004 | Nhật ký kiểm toán (`audit_logs`) cho mọi thao tác ghi: ai, khi nào, giá trị trước/sau, IP<br>*Còn thiếu: Đã lưu người làm, thời điểm, giá trị sau; chưa lưu giá trị trước và IP* | M | ◐ |
| FR-ADM-005 | Quản lý ticket báo sai giá | M | ✓ |
| FR-ADM-006 | Báo cáo: lượt so sánh, click-out theo nhà cung cấp, độ tươi dữ liệu, kết quả đo độ chính xác<br>*Còn thiếu: Đã có tổng lượt so sánh, click-out 24 giờ và độ tươi; chưa tách theo nhà cung cấp* | S | ◐ |

### 4.7 AUTH — Tài khoản · P2

> **Tắt mặc định từ `v0.6.0`.** Biến `ACCOUNTS_ENABLED` (mặc định `false`) điều khiển AUTH, NTF, ALR, RMD và RCV. Khi tắt: không có nút đăng nhập; `/tai-khoan/*`, `/r/*`, webhook Telegram và `/dang-nhap` trả 404; các việc nền xét cảnh báo và nhắc gửi không chạy. Riêng quản trị viên vẫn đăng nhập được qua `/admin` (FR-AUTH-006). Cột TT ở các nhóm này cho biết code đã làm tới đâu, không phải tính năng đang mở.

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-AUTH-001 | Đăng nhập Google (OAuth2/OIDC + PKCE) hoặc OTP email (6 số, hết hạn sau 10 phút, tối đa 5 lần nhập sai, tối đa 5 mã/giờ/email). Facebook/Zalo/LINE/Apple: HPT | M | ✓ |
| FR-AUTH-002 | Phiên đăng nhập phía server (bảng `sessions`, chỉ lưu SHA-256 của token), cookie `wc_session` với `HttpOnly; Secure; SameSite=Lax`, hết hạn sau 30 ngày kể từ lúc đăng nhập | M | ✓ |
| FR-AUTH-003 | Mọi form thay đổi dữ liệu phải kèm trường ẩn `csrf` khớp với cookie `wc_csrf` (double-submit). API JSON công khai không dùng phiên nên không cần | M | ✓ |
| FR-AUTH-004 | Google và OTP có cùng email thì dùng chung một tài khoản | S | ✓ |
| FR-AUTH-005 | Xóa tài khoản: gõ lại email để xác nhận, xóa hẳn ngay cùng cảnh báo, nhắc nhở, kênh và link; xuất dữ liệu cá nhân (JSON) theo yêu cầu | M | ✓ |
| FR-AUTH-006 | Khi `ACCOUNTS_ENABLED=false`, chỉ email đã có vai trò `DATA_OPS` hoặc `ADMIN` mới đăng nhập được (cả OTP và Google); email khác không được tạo mã hay tài khoản, và trang xin mã trả lời giống nhau cho mọi email | M | ✓ |

### 4.8 NTF — Thông báo đa kênh · P2

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-NTF-001 | Gửi được qua hai kênh **Telegram** và **Email**; LINE/Zalo/Messenger là HPT | M | ✓ |
| FR-NTF-002 | Liên kết Telegram bằng `link_token` (ngẫu nhiên 128-bit, sống 15 phút) gắn vào deeplink `t.me/<bot>?start=<token>` | M | ✓ |
| FR-NTF-003 | Webhook Telegram xác thực bằng header `X-Telegram-Bot-Api-Secret-Token` (hoặc dùng long polling khi chạy cục bộ) | M | ✓ |
| FR-NTF-004 | Outbox pattern: ghi `notifications` trong cùng transaction với sự kiện, worker gửi và thử lại theo backoff mũ (tối đa 5 lần); lỗi vĩnh viễn (bị chặn) thì đặt kênh `DISCONNECTED`<br>*Còn thiếu: Chưa cùng transaction với sự kiện; lỗi vĩnh viễn chưa đặt `DISCONNECTED`* | M | ◐ |
| FR-NTF-005 | Tin nhắn tiếng Việt, có link hoặc nút về trang so sánh với tham số sẵn<br>*Còn thiếu: Tin dạng chữ có link; chưa có nút* | M | ◐ |
| FR-NTF-006 | Hỗ trợ lệnh trong chat: `TẮT`/`STOP` (tạm dừng cảnh báo), `TỶ GIÁ` (trả tỷ giá + kênh tốt nhất) | S | ✓ |

### 4.9 ALR — Cảnh báo tỷ giá (F05) · P2

| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-ALR-001 | Loại: `MID_RATE_ABOVE`, `MID_RATE_BELOW`, `RECEIVE_AMOUNT_ABOVE` (với số tiền gửi, xét kênh tốt nhất của hành lang), `CHANGE_PCT_24H`, `TREND_VERY_GOOD` | M | ✓ |
| FR-ALR-002 | Tối đa 10 cảnh báo `ACTIVE` mỗi người dùng | M | ✓ |
| FR-ALR-003 | Sau mỗi lượt kéo tỷ giá, tải các cảnh báo đang bật (index `pair, status, armed`), đánh giá và tạo `alert_events` | M | ✓ |
| FR-ALR-004 | Trễ từ lúc ghi tỷ giá tới lúc gọi API kênh ≤ 1 phút (p95)<br>*Còn thiếu: Outbox quét mỗi 10 giây; chưa đo p95* | M | ◐ |
| FR-ALR-005 | Hysteresis & cooldown theo BR-12; khung giờ im lặng theo múi giờ của người dùng | M | ✓ |
| FR-ALR-006 | Chế độ `ONCE` (tự chuyển `COMPLETED`) và `RECURRING` | M | ✓ |

### 4.10 PRM — Ưu đãi (F06) · P3
| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-PRM-001 | CRUD ưu đãi (loại theo §3.5, điều kiện, mã, hạn, nguồn, `new_customer_only`, sản phẩm áp dụng) | M | ✓ |
| FR-PRM-002 | Ưu đãi hết hạn không hiển thị và không được áp dụng: lọc theo `starts_at`, `ends_at` ngay lúc truy vấn, không cần job (BR-04) | M | ✓ |
| FR-PRM-003 | Người dùng báo "mã không dùng được"; ≥ 3 lần/24 giờ thì đặt `UNDER_REVIEW` | S | ✓ |
| FR-PRM-004 | Người dùng gửi ưu đãi mới (vào hàng chờ duyệt) | C | ✗ |
| FR-PRM-005 | Ưu đãi hãng ghi trên chính trang đang thu thập được đọc tự động mỗi giờ (`origin = AUTO`): còn trên trang thì gia hạn 3 ngày, bị gỡ thì ngừng; ưu đãi quản trị viên đã tắt không tự bật lại | S | ✓ |

### 4.11 RMD — Nhắc nhở & ngày gửi (F07) · P3
| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-RMD-001 | CRUD nhắc nhở: hành lang, ngày lĩnh lương (1–31; tháng thiếu ngày thì lấy ngày cuối tháng), số tiền, cửa sổ (0–7 ngày), giờ gửi tin, kênh | M | ✓ |
| FR-RMD-002 | Job chạy mỗi 15 phút, tìm nhắc nhở đến hạn trong múi giờ của người dùng, gửi tin có `delta_vs_yesterday` (§3.9) và nhãn F04 | M | ✓ |
| FR-RMD-003 | Đánh dấu "đã gửi kỳ này" thì dừng nhắc tới kỳ sau | M | ✓ |

### 4.12 TOOL — Công cụ tính (F11, F12, F20) · P2
| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-TOOL-001 | API gộp/lẻ theo §3.6 (P2) | M | ✓ |
| FR-TOOL-002 | API chia luồng theo §3.7, timeout tính toán 500 ms; có hàm vét cạn để đối chứng với số tiền nhỏ<br>*Còn thiếu: Vét cạn chỉ dùng trong test tự động; chưa có timeout* | M | ◐ |
| FR-TOOL-003 | API quy đổi lương & tăng ca theo §3.11 (P2) | M | ✓ |

### 4.13 CARD — Phiếu so sánh (F13) · P2
| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-CARD-001 | Render PNG 1080×1350 từ `comparison_id` + `product_id` (+ tên người nhận tùy chọn ≤ 30 ký tự) bằng module `card` (dựng SVG → `resvg`) | M | ✓ |
| FR-CARD-002 | Nhúng font hỗ trợ đầy đủ tiếng Việt; kiểm thử so ảnh với bản mẫu<br>*Còn thiếu: Font tiếng Việt đã nhúng; chưa có test so ảnh* | M | ◐ |
| FR-CARD-003 | Render khi được yêu cầu tại `/c/{comparison_id}/card.png?product=…`, cache file trên đĩa 30 ngày (không dùng S3/CDN); ảnh chứa QR tới `/c/{comparison_id}` | M | ✓ |
| FR-CARD-004 | Thời gian render ≤ 300 ms p95 (không tính upload)<br>*Ghi chú: Chưa đo* | S | ✗ |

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
| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-GUI-001 | CMS nội dung theo nhà cung cấp × quốc gia: các bước, ảnh đúng/sai, lỗi thường gặp, thuật ngữ song ngữ<br>*Còn thiếu: 2 bài mẫu, chưa có ảnh* | M | ◐ |
| FR-GUI-002 | Phiên bản nội dung, `reviewed_at`; quá 180 ngày thì gắn nhãn "Có thể đã cũ"<br>*Còn thiếu: Có nhãn quá 180 ngày; chưa lưu phiên bản nội dung* | M | ◐ |
| FR-GUI-003 | SSR đầy đủ, có metadata SEO và dữ liệu cấu trúc `HowTo`<br>*Còn thiếu: Render ở server; chưa có dữ liệu cấu trúc `HowTo`* | S | ◐ |

### 4.16 DOC — Kiểm tra hồ sơ (F16) · HPT
> Hướng phát triển: không triển khai trong đồ án.

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-DOC-001 | Rule engine: `doc_rules(country, provider_id?, purpose, amount_min, amount_max, documents[])`; khớp rule cụ thể nhất (có provider > không có provider) | M |
| FR-DOC-002 | Mỗi tài liệu có `requirement ∈ {REQUIRED, OFTEN_ASKED, RECOMMENDED}`, mô tả, tên gốc tiếng bản địa | M |

### 4.17 SCAM — Kiểm tra lừa đảo (F18) · P3 (bản đơn giản: FR-SCM-001…003 với nguồn là danh sách cấp phép; báo cáo cộng đồng là HPT)
| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-SCM-001 | Nhận dạng loại input: URL/fanpage, số điện thoại (chuẩn E.164), số tài khoản (chỉ chữ số), tên tổ chức (chuẩn hóa không dấu, viết thường) | M | ✓ |
| FR-SCM-002 | Đối chiếu: (1) danh sách cấp phép (`licenses` + `licensed_entities` import từ cơ quan quản lý, so khớp gần đúng bằng `pg_trgm`); (2) `scam_entities` (khóa là `HMAC-SHA256(pepper, normalized_value)`); (3) cảnh báo chính thức<br>*Còn thiếu: Mới có nguồn (1)* | M | ◐ |
| FR-SCM-003 | Trả `verdict ∈ {LICENSED, NOT_FOUND, WARNING_OFFICIAL, WARNING_COMMUNITY}` cùng lý do, nguồn và nội dung giáo dục<br>*Còn thiếu: Mới có `LICENSED`, `NOT_FOUND`* | M | ◐ |
| FR-SCM-004 | Báo cáo kênh đáng ngờ; chỉ lưu hash và bản che (`****1234`) (BR-15) | M | ✗ |
| FR-SCM-005 | Giới hạn 30 lượt kiểm tra/giờ/IP để chống dò quét dữ liệu | M | ✗ |

### 4.18 CMY — Hỏi đáp cộng đồng (F21) · HPT
> Hướng phát triển: không triển khai trong đồ án.

| Mã | Yêu cầu | Ưu tiên |
|---|---|---|
| FR-CMY-001 | Câu hỏi/trả lời theo `market ∈ {JP, KR, TW, WEST}`, thẻ chủ đề, bình chọn, chấp nhận câu trả lời | M |
| FR-CMY-002 | Tìm kiếm full-text tiếng Việt (Postgres `unaccent` + `tsvector`) | S |
| FR-CMY-003 | Kiểm duyệt trước với tài khoản < 7 ngày; bộ lọc nội dung mời chào đổi tiền (BR-22) | M |

### 4.19 RCV — Recipient View (F14) · P3
| Mã | Yêu cầu | Ưu tiên | TT |
|---|---|---|---|
| FR-RCV-001 | Tạo link với token ngẫu nhiên ≥ 128-bit (hai UUID v4 dạng hex); chỉ lưu `SHA-256(token)` | M | ✓ |
| FR-RCV-002 | Trang công khai `/r/{token}` hiển thị dòng thời gian từ ETA §3.10; header `noindex`, `Referrer-Policy: no-referrer` | M | ✓ |
| FR-RCV-003 | Người nhận bấm "Đã nhận được tiền" thì ghi `received_at` và thông báo người gửi | M | ✓ |
| FR-RCV-004 | Thu hồi link; hết hạn mặc định 7 ngày, tối đa 30 ngày (BR-16) | M | ✓ |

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
F17 (Sổ thu chi) và F19 (Bản đồ điểm tiền mặt) đã bị loại khỏi phạm vi vì không phù hợp với web app (xem [Kế hoạch §4.3](01-ke-hoach-phat-trien.md#43-tính-năng-đã-loại-vì-không-phù-hợp-với-web)). Thông tin điểm nộp tiền mặt được thay bằng FR-LIC-005.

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
| BR-01 | **Xếp hạng:** SEND theo `V` giảm dần; RECEIVE theo `P` tăng dần. Nếu bằng nhau thì xét theo `product_id` để thứ tự luôn ổn định. Sản phẩm `eligible=false` luôn xếp cuối |
| BR-02 | **Điều kiện niêm yết:** nhà cung cấp có ≥ 1 giấy phép `VERIFIED`, chưa hết hạn, tại quốc gia nguồn của hành lang; nhà cung cấp và sản phẩm `ACTIVE`; có biểu phí và tỷ giá `PUBLISHED` |
| BR-03 | **Tài trợ:** không có vị trí tài trợ. Hàm xếp hạng chỉ nhận số tiền thực nhận hoặc phải trả, không có tham số nào khác. Nếu sau này có tài trợ thì thẻ phải tách riêng và có nhãn "Tài trợ" |
| BR-04 | **Ưu đãi:** chỉ áp dụng khi `apply_promos=true`, ưu đãi `ACTIVE`, `starts_at ≤ now < ends_at`, khớp sản phẩm và số tiền; tối đa 1 ưu đãi/sản phẩm; kết quả ghi ưu đãi đã áp dụng (`promo`) và `first_transfer_only` |
| BR-05 | **Tỷ giá tham chiếu:** dùng bản ghi `M` mới nhất. Nếu bản mới nhất cũ hơn 36 giờ (nguồn miễn phí cập nhật theo ngày) thì không tính phí ẩn (`cost = null`) và `mid_rate.stale = true` |
| BR-06 | **Độ tươi báo giá:** `fresh_threshold` theo nguồn: PublicApi/Scrape 6 giờ, Manual 72 giờ (nhập tay 2–3 lần/tuần). Vượt ngưỡng thì nhãn `STALE`; quá 7 ngày thì loại khỏi so sánh. Ngưỡng cấu hình qua `API_STALE_HOURS`, `MANUAL_STALE_HOURS`, `EXCLUDE_AFTER_HOURS` |
| BR-07 | **Làm tròn:** tính bằng `Decimal` với độ chính xác đầy đủ; `V` làm tròn theo `vnd_rounding` của sản phẩm (mặc định Floor1); ngoại tệ theo đơn vị nhỏ nhất ISO 4217; số hiển thị phí ẩn làm tròn tới 1.000đ kèm dấu "~" |
| BR-08 | **Chuẩn hóa so sánh:** SEND luôn so trên cùng `P = A` (xem §3.2) |
| BR-09 | **Hạn mức:** số tiền ngoài `[min, max]` một lần thì `eligible=false`, `ineligible_reason = BELOW_MIN | ABOVE_MAX` |
| BR-10 | **ETA:** theo §3.10; ngày lễ lấy từ bảng `holidays` |
| BR-11 | **Markup âm:** nếu `R > M` thì hiển thị là lợi ("tốt hơn thị trường x%"), không gọi là phí |
| BR-12 | **Cảnh báo:** điều kiện đúng và `armed=true` thì gửi, đặt `armed=false`. Chỉ `re-arm` khi điều kiện sai với vùng đệm 0,1% (ví dụ ngưỡng ≥ 172 thì re-arm khi M < 171,828). Chế độ RECURRING có cooldown 24 giờ. Không gửi trong khung giờ im lặng: dời tới cuối khung và đánh giá lại |
| BR-13 | **Nhãn xu hướng:** theo §3.8; luôn kèm miễn trừ; không dùng động từ tương lai |
| BR-14 | **Đánh giá:** 1 đánh giá/người dùng/nhà cung cấp/30 ngày; chỉ số tổng hợp khi n ≥ 5; huy hiệu "Đã xác minh" khi bằng chứng được duyệt |
| BR-15 | **Kiểm tra lừa đảo:** không ghi nội dung người dùng nhập vào CSDL. Khi có báo cáo cộng đồng (HPT) thì chỉ lưu HMAC + 4 số cuối; nhãn cộng đồng phải ghi "chưa xác minh" nếu chưa có bằng chứng chính thức; không dùng câu khẳng định "lừa đảo" |
| BR-16 | **Recipient link:** token ≥ 128-bit; TTL mặc định 7 ngày, tối đa 30; không hiển thị số tiền nếu người gửi không chọn |
| BR-17 | **Chia luồng:** tối đa 3 phần; chỉ gợi ý khi lợi ích ≥ max(50.000đ; 0,1% V*); luôn kèm cảnh báo tuân thủ |
| BR-18 | **Lưu trữ:** log so sánh ẩn danh và audit log giữ trong suốt thời gian đồ án; ảnh phiếu lưu 30 ngày; dữ liệu cá nhân của người thử nghiệm bị xóa sau khi bảo vệ |
| BR-19 | **Maker–checker:** tỷ giá nhập tay hoặc thu thập lệch > 5% so với M thì ở trạng thái `QUARANTINED`, cần người khác người nhập duyệt. Kiểm tra phí thay đổi > 50%: chưa làm |
| BR-20 | **Click-out:** không truyền dữ liệu nào của người dùng sang nhà cung cấp; `cid` (comparison_id) chỉ dùng để ghi nhận nội bộ; tham số affiliate là HPT |
| BR-21 | **Báo sai giá:** ≥ 3 báo cáo đang mở trong 1 giờ cho cùng sản phẩm thì gắn `under_review`, kết quả vẫn hiển thị nhưng có nhãn "Đang kiểm tra lại" |
| BR-22 | **Nội dung cộng đồng:** chặn hoặc giữ bài chứa số tài khoản/số điện thoại kèm từ khóa đổi tiền ("đổi yên", "chuyển tay", "tỷ giá cao hơn ngân hàng"…), danh sách từ khóa do Admin cấu hình |

---

## 6. Mô hình dữ liệu

### 6.1 ERD (bảng đang có, rút gọn)

```mermaid
erDiagram
  CORRIDOR ||--o{ PRODUCT : has
  PROVIDER ||--o{ PRODUCT : offers
  PROVIDER ||--o{ LICENSE : holds
  PRODUCT ||--o{ FEE_SCHEDULE : "versioned"
  PRODUCT ||--o{ PROVIDER_RATE : "time series"
  PRODUCT ||--o{ PROMO : has
  PROMO ||--o{ PROMO_FEEDBACK : receives
  PRODUCT ||--o{ PRICE_REPORT : receives
  COMPARISON ||--o{ CLICK_OUT : produces
  PRODUCT ||--o{ CLICK_OUT : targets
  USER ||--o{ SESSION : has
  USER ||--o{ NOTIFICATION_CHANNEL : links
  USER ||--o{ ALERT : sets
  ALERT ||--o{ ALERT_EVENT : fires
  USER ||--o{ REMINDER : sets
  USER ||--o{ NOTIFICATION : receives
  USER ||--o{ RECIPIENT_LINK : creates
  PRODUCT ||--o{ RECIPIENT_LINK : "used by"
  PROVIDER |o--o{ GUIDE : about
```

`mid_rates`, `bank_rates`, `holidays`, `licensed_entities`, `otp_codes`, `oauth_states`, `audit_logs` là bảng độc lập, không có khóa ngoại.

### 6.2 Bảng chính

Định nghĩa đầy đủ: [migrations/](../migrations). Migration `0001`–`0007` nằm trong binary và tự chạy khi khởi động. Khóa chính là UUID, trừ các bảng nhật ký dùng `bigserial`. Mọi cột tiền và tỷ giá dùng `numeric(20,6)`; thời gian là `timestamptz` (UTC).

| Bảng | Cột chính | Ghi chú |
|---|---|---|
| `corridors` | `code` (khóa chính, `JP-VN-JPY-VND`), `source_country`, `source_currency`, `target_currency`, `source_tz`, `default_amount`, `sort_order`, `status` | |
| `providers` | `id`, `slug`, `name`, `legal_name`, `logo_url`, `website_url`, `vi_support`, `status` | |
| `licenses` | `provider_id`, `country`, `regulator`, `license_type`, `license_no`, `status` (`VERIFIED/PENDING/REVOKED/EXPIRED`), `verified_at`, `expires_at`, `source_url` | |
| `products` | `provider_id`, `corridor_code`, `pay_in`, `payout`, `fee_mode`, `payout_fee_vnd`, `limit_min`, `limit_max`, `vnd_rounding`, `schedule` (jsonb cho ETA), `cash_payin_info`, `notice`, `website_url`, `status`, `under_review` | `notice`: điều kiện người gửi, hiện trên thẻ |
| `fee_schedules` | `product_id`, `version`, `valid_from`, `tiers` (jsonb, danh sách bậc phí), `created_by`, `approved_by` | Bản hiệu lực là bản có `valid_from` lớn nhất ≤ hiện tại |
| `provider_rates` | `product_id`, `captured_at`, `min_amount`, `rate`, `source`, `status` (`PUBLISHED/QUARANTINED/REJECTED`), `created_by`, `approved_by` | Index `(product_id, captured_at desc)` |
| `mid_rates` | `pair`, `captured_at`, `rate`, `source` | Materialized view `mid_rates_1d`: giá đóng cửa ngày, giờ VN |
| `bank_rates` | `bank`, `currency`, `captured_at`, `buy_cash`, `buy_transfer`, `sell`, `source_url` | Mốc Vietcombank |
| `holidays` | `country`, `date`, `name` | |
| `promos` | `product_id`, `title`, `kind`, `value`, `code`, `new_customer_only`, `min_amount`, `max_amount`, `starts_at`, `ends_at`, `terms`, `source_url`, `status`, `origin` (`MANUAL/AUTO`) | |
| `promo_feedback` | `promo_id`, `works`, `created_at` | |
| `comparisons` | `id`, `corridor_code`, `mode`, `amount`, `filters` (jsonb), `apply_promos`, `created_at` | Không lưu IP hay phiên |
| `click_outs` | `comparison_id`, `product_id`, `created_at` | |
| `price_reports` | `product_id`, `comparison_id`, `reason`, `observed_rate`, `observed_fee`, `note`, `status` (`OPEN/RESOLVED/REJECTED`) | |
| `audit_logs` | `actor`, `action`, `entity`, `entity_id`, `before`, `after`, `created_at` | `before` hiện chưa được ghi |
| `users` | `id`, `email` (duy nhất, viết thường), `display_name`, `role` (`MEMBER/DATA_OPS/ADMIN`), `timezone` | |
| `sessions` | `token_hash` (SHA-256), `user_id`, `expires_at` | |
| `otp_codes`, `oauth_states` | `email`, `code_hash`, `attempts`, `expires_at`; `state`, `verifier`, `redirect`, `expires_at` | Dữ liệu đăng nhập tạm thời |
| `notification_channels` | `user_id`, `kind` (`TELEGRAM/EMAIL`), `address`, `status`, `verified_at` | `address` lưu dạng thường, chưa mã hóa |
| `channel_link_tokens` | `token`, `user_id`, `kind`, `expires_at` | Mã liên kết Telegram, 15 phút |
| `alerts` | `user_id`, `kind`, `pair`, `corridor_code`, `threshold`, `send_amount`, `channels[]`, `mode`, `quiet_start`, `quiet_end`, `armed`, `status`, `last_triggered_at` | Index `(pair, status, armed)` |
| `alert_events` | `alert_id`, `triggered_at`, `snapshot` (jsonb) | |
| `notifications` (outbox) | `user_id`, `kind`, `address`, `subject`, `body`, `status`, `attempts`, `next_attempt_at`, `sent_at`, `error` | |
| `reminders` | `user_id`, `corridor_code`, `payday`, `amount`, `window_days`, `send_hour_local`, `channels[]`, `last_completed_period`, `last_sent_on`, `status` | |
| `recipient_links` | `user_id`, `token_hash`, `product_id`, `submitted_at`, `expected_vnd`, `show_amount`, `recipient_label`, `expires_at`, `received_at`, `revoked_at` | |
| `guides` | `slug`, `provider_id`, `country`, `title`, `summary`, `body_md`, `reviewed_at`, `status` | |
| `licensed_entities` | `name`, `name_normalized`, `country`, `regulator`, `license_no`, `source_url` | Index `pg_trgm` |

**Chưa có bảng** (dự kiến cho phần chưa làm và HPT): `best_quote_snapshots`; `scam_entities`, `scam_reports`; `reviews*`; `doc_rules`; `cmy_*`; `transfers`, `dependents`, `tax_*`; `overtime_rules`.

### 6.3 Ánh xạ kiểu Rust ↔ CSDL
- `Decimal` ↔ `numeric` (feature `sqlx/rust_decimal`).
- `Uuid` ↔ `uuid`.
- Enum ↔ `text` + `CHECK`; đổi qua lại bằng tên `SCREAMING_SNAKE_CASE` của `serde`.
- `DateTime<Utc>` (`chrono`) ↔ `timestamptz`; luôn lưu UTC.

---

## 7. Giao diện bên ngoài

### 7.1 Giao diện người dùng
- Trang render ở server bằng Askama (SEO tốt, nhẹ cho điện thoại yếu); htmx thay từng phần trang (danh sách kết quả); `static/js/chart.js` vẽ biểu đồ SVG từ `GET /api/v1/rates/mid/history`.
- Trang chính: `/` (so sánh), `/nha-cung-cap/{slug}`, `/bieu-do/{pair}`, `/phuong-phap`, `/cong-cu/{gop-don|chia-luong|quy-doi-luong}`, `/uu-dai`, `/kiem-tra`, `/huong-dan`, `/tai-khoan/*`, `/c/{comparison_id}` (mở lại so sánh), `/r/{token}` (người nhận), `/admin/*`. Danh sách đầy đủ: [04-API §5](04-API.md#5-trang-html).
- Mọi trang có chân trang *"Dự án học thuật — số liệu mang tính tham khảo"*.

### 7.2 Nguồn dữ liệu
| Giao diện | Giao thức | Ghi chú |
|---|---|---|
| open.er-api.com | HTTPS/JSON | Tỷ giá thị trường 3 đồng tiền, cập nhật theo ngày |
| fawazahmed0/currency-api | HTTPS/JSON | Dự phòng và lịch sử 90 ngày |
| Wise Comparison API v4 | HTTPS/JSON | Tỷ giá thị trường JPY, CNY; phí và tỷ giá của Wise |
| Vietcombank | HTTPS/XML công khai | Mốc "đổi qua ngân hàng", không dùng làm `M` |
| DCOM, Brastel, E9pay, Cross | HTTPS/HTML hoặc JSON của chính trang | Quy tắc FR-ING-006 |
| Danh sách giấy phép | Nhập từ danh sách công bố của cơ quan quản lý | |

### 7.3 Kênh nhắn tin
| Kênh | Mức | Cơ chế | Liên kết tài khoản | Ghi chú |
|---|---|---|---|---|
| Telegram | P2 | Bot API `sendMessage` | `/start <token>` | Miễn phí |
| Email | P2 | SMTP (`lettre`) qua dịch vụ có gói miễn phí | Email đăng nhập đã xác minh | Giới hạn vài trăm email/ngày |
| LINE, Zalo, Messenger | HPT | Messaging API / OA-ZNS / Send API | Follow event, `ref` | Cần tài khoản doanh nghiệp, phí gửi tin hoặc duyệt app |

Telegram và Email đã có trong code nhưng **chưa được cấu hình trên web thật**. Thiếu SMTP thì mã OTP chỉ ghi ra log máy chủ.

### 7.4 Giao diện API
Xem [04-API.md](04-API.md) và [openapi.yaml](openapi.yaml). Các đường dẫn `/v1/...` trong tài liệu này là tương đối với base `/api` (đường dẫn đầy đủ: `/api/v1/...`).

---

## 8. Yêu cầu phi chức năng

Mục tiêu đặt theo quy mô đồ án (1 máy chủ nhỏ, vài chục người dùng thử nghiệm). Cột "Tình trạng" ghi tại `v0.6.0`; **chưa đo** nghĩa là chưa có số liệu, không phải đã đạt.

| Mã | Nhóm | Yêu cầu | Cách đo | Tình trạng |
|---|---|---|---|---|
| NFR-01 | Hiệu năng | `POST /api/v1/quotes/compare` p95 ≤ 200 ms ở 50 request/giây trên máy 1 vCPU/1 GB | `oha` | Chưa đo tải |
| NFR-02 | Hiệu năng | Engine so sánh 30 sản phẩm ≤ 1 ms; chia luồng (N = 400, 40 sản phẩm, K = 3) ≤ 100 ms | `criterion` | Chưa đo bằng benchmark |
| NFR-03 | Hiệu năng | Trang so sánh: Lighthouse mobile Performance ≥ 85; tổng JS ≤ 100 KB (gzip) | Lighthouse | Chưa đo Lighthouse. JS chỉ gồm htmx và `chart.js` |
| NFR-04 | Sẵn sàng | Bản triển khai hoạt động trong giai đoạn thử nghiệm và bảo vệ; có phương án chạy cục bộ bằng `docker compose` | Uptime monitor miễn phí | Đang chạy. Chưa có giám sát uptime; chưa thử `docker compose` |
| NFR-05 | Độ tươi dữ liệu | M cập nhật ≤ 36 giờ; dữ liệu nhà cung cấp ≤ 72 giờ (BR-05, BR-06) | Trang admin | Dữ liệu kéo mỗi giờ; ngưỡng nhãn có trong code |
| NFR-06 | Độ chính xác | Sai lệch V so với máy tính phí công khai của nhà cung cấp ≤ 0,5% trên ≥ 20 mẫu | Bảng đo tuần 15 | Chưa đo |
| NFR-07 | Đúng đắn | 100% golden test §3.4 và property test §3.2 xanh; chia luồng trùng kết quả vét cạn trên 100% bộ test nhỏ | CI | Đạt, chạy trong CI |
| NFR-08 | Bảo mật | HTTPS; cookie `Secure/HttpOnly/SameSite`; CSRF token; truy vấn tham số hóa; rate limit | Checklist OWASP Top 10 | Đã cài đủ trong ứng dụng. Cloudflare chưa bật chuyển hướng HTTP → HTTPS; chưa rà checklist OWASP |
| NFR-09 | Bảo mật | `#![forbid(unsafe_code)]`; `cargo audit` không có lỗ hổng mức cao | CI | `unsafe_code = forbid` đã bật; `cargo audit` chưa có trong CI |
| NFR-10 | Quyền riêng tư | So sánh không cần đăng nhập, không cookie theo dõi bên thứ ba; chỉ lưu email/Telegram chat id | Review | Đạt |
| NFR-11 | Bảo trì | Độ phủ test ≥ 80% cho `quote-engine`, `eta`, `insights`; `clippy -D warnings` sạch | `cargo llvm-cov`, CI | `clippy` sạch trong CI; chưa đo độ phủ |
| NFR-12 | Khả dụng | Điểm SUS ≥ 70 với 5–10 người dùng thử; cỡ chữ ≥ 16px, vùng chạm ≥ 44px | Khảo sát | Chưa khảo sát |
| NFR-13 | Rate limit | 60 request/phút/IP cho so sánh, công cụ và request ghi; 600 request/phút/IP cho GET; trả 429 kèm `Retry-After` | Middleware trong bộ nhớ, cửa sổ cố định 1 phút; IP lấy từ `CF-Connecting-IP` khi `TRUST_PROXY=true` | Đã làm, có test |
| NFR-14 | Triển khai | Một lệnh `docker compose up` dựng toàn bộ hệ thống kèm dữ liệu mẫu | Kiểm tra trên máy sạch | Đã viết file, chưa build thử |

---

## 9. Bảo mật & quyền riêng tư

| Chủ đề | Biện pháp |
|---|---|
| Xác thực | Google OAuth2 + PKCE; OTP email có giới hạn tần suất; phiên server-side trong Postgres |
| Phân quyền | Thành viên chỉ truy cập dữ liệu của mình (lọc theo `user_id` ở mọi truy vấn); `/admin` yêu cầu `role ∈ {ADMIN, DATA_OPS}` |
| CSRF/CORS | Cùng origin, không bật CORS; CSRF token cho mọi request ghi |
| Webhook Telegram | Secret token header; bỏ qua cập nhật không hợp lệ |
| Đầu vào/đầu ra | Kiểm tra tay ở từng handler, trả lỗi theo trường; sqlx tham số hóa; Askama tự escape HTML |
| Bí mật | File `.env` (không commit) và `/etc/wischeck/wischeck.env` trên máy chủ, quyền `640`. Địa chỉ email và chat id chưa mã hóa ở mức trường |
| Máy chủ | Chỉ mở cổng SSH (đăng nhập bằng khóa); web nghe trên `127.0.0.1`, ra ngoài qua Cloudflare Tunnel; dịch vụ chạy bằng user riêng |
| Dữ liệu cá nhân | Xin đồng ý khi thử nghiệm; nút xóa tài khoản (FR-AUTH-005); xóa toàn bộ sau khi bảo vệ |
| Ghi log | `tracing` ra `journald`. Khi chưa có SMTP, mã OTP và email người nhận nằm trong log, nên chỉ quản trị máy chủ được đọc |

---

## 10. Kiến trúc triển khai

Chi tiết: [06-ke-hoach-trien-khai.md](06-ke-hoach-trien-khai.md).

| Thành phần | Cấu hình | Ghi chú |
|---|---|---|
| `wischeck` (1 binary: HTML + `/api/v1` + job nền) | Dịch vụ systemd trên VM 2 vCPU / 1 GiB, nghe `127.0.0.1:8080` | Có sẵn `Dockerfile` để chạy cục bộ |
| PostgreSQL 16 | Cùng VM, kết nối qua unix socket | Script `pg_dump` chạy bằng cron hằng ngày, giữ 7 bản trên cùng máy; chưa đẩy ra ngoài máy, xem [06 §6](06-ke-hoach-trien-khai.md#6-việc-còn-lại) |
| HTTPS | Cloudflare Tunnel | Không mở cổng web trên VM |
| CI/CD | GitHub Actions: fmt → clippy → test (Postgres 14) → kiểm tra quy chuẩn giao diện. Gắn tag `v*`: test → build gói cài đặt → GitHub Release | Cài lên máy chủ bằng `install.sh`, tự quay lại bản cũ nếu lỗi |

**Job nền (chạy trong cùng tiến trình):**

| Job | Lịch | Mức |
|---|---|---|
| Kéo tỷ giá thị trường, tỷ giá Vietcombank và giá các hãng, rồi đánh giá cảnh báo | Mỗi 60 phút, khi `FX_POLL=true` | P1, P2 |
| Nạp lịch sử cho cặp tiền có dưới 20 điểm | Cùng lượt trên | P1 |
| Gửi outbox `notifications` (20 tin/lượt, thử lại tối đa 5 lần) | Mỗi 10 giây | P2 |
| Nhắc gửi | Mỗi 15 phút | P3 |
| Nhận tin Telegram bằng long polling | Liên tục, khi có token và không dùng webhook | P2 |
| Dọn ảnh phiếu cũ hơn 30 ngày | Mỗi ngày | P2 |
| Làm mới giá của nhà cung cấp mẫu | Mỗi 10 phút, khi `DEMO_MODE=true` | P1 |

---

## 11. Ma trận truy vết

Cột "Trang web" và "API JSON" ghi những gì **đang chạy**. "—" nghĩa là không có dạng đó. Đặc tả API dự kiến cho phần chưa làm: [04-API §6](04-API.md#6-phần-dự-kiến-chưa-có).

| Tính năng | Mức | Use case (URD) | Yêu cầu chức năng (SRS) | BR | Trang web | API JSON (`/api/v1`) |
|---|---|---|---|---|---|---|
| F01 | P1 | UC-01, 02, 06, 07 | FR-CAL-001…012 | 01–09, 11, 20, 21 | `/`, `/so-sanh`, `/c/{id}`, `/out/{product_id}`, `/bao-sai-gia` | `GET /corridors`, `POST /quotes/compare`, `GET /out/{product_id}` |
| F02 | P1 | UC-03 | FR-FLT-001…007 | 10 | Bộ lọc trên `/` | `filters` của `POST /quotes/compare` |
| F03 | P1 | UC-04 | FR-RATE-001…004, 006, 007 | 05 | `/bieu-do/{pair}` | `GET /rates/mid`, `GET /rates/mid/history` |
| F04 | P2 | UC-09 | FR-RATE-005 | 13 | `/`, `/bieu-do/{pair}` | `GET /rates/trend` |
| F05 | P2 | UC-12 | FR-ALR-001…006 | 12 | `/tai-khoan/canh-bao` | — |
| F06 | P3 | UC-13 | FR-PRM-001…005 | 04 | `/uu-dai`, `/admin/promos` | `apply_promos` của `POST /quotes/compare` |
| F07 | P3 | UC-14 | FR-RMD-001…003 | — | `/tai-khoan/nhac-nho` | — |
| F08 | HPT | UC-18, 19 | FR-REV-001…006 | 14, 18 | — | — |
| F09 | P3 | UC-20 | FR-GUI-001…003 | — | `/huong-dan`, `/admin/guides` | — |
| F10 | P1 | UC-05, 08 | FR-LIC-001…005, FR-ADM-* | 02 | `/nha-cung-cap/{slug}`, `/admin/*` | `GET /providers`, `GET /providers/{slug}` |
| F11 | P2 | UC-15 | FR-TOOL-001 | — | `/cong-cu/gop-don` | `POST /tools/batch-vs-single` |
| F12 | P2 | UC-24 | FR-TOOL-002 | 17 | `/cong-cu/chia-luong` | `POST /tools/split-transfer` |
| F13 | P2 | UC-16 | FR-CARD-001…004 | — | `/c/{id}/phieu`, `/c/{id}/card.png` | — |
| F14 | P3 | UC-25, 26 | FR-RCV-001…004 | 16 | `/tai-khoan/nguoi-nhan`, `/r/{token}` | — |
| F15 | HPT | UC-27 | FR-TAX-001…005 | — | — | — |
| F16 | HPT | UC-21 | FR-DOC-001…002 | — | — | — |
| F18 | P3 | UC-22 | FR-SCM-001…005 | 15 | `/kiem-tra`, `/admin/licensed` | — |
| F20 | P2 | UC-17 | FR-TOOL-003 | — | `/cong-cu/quy-doi-luong` | `POST /tools/salary-convert` |
| F21 | HPT | UC-23 | FR-CMY-001…003 | 22 | — | — |
| AUTH | P2 | UC-10 | FR-AUTH-001…006 | — | `/dang-nhap`, `/tai-khoan` | — |
| NTF | P2 | UC-11 | FR-NTF-001…006 | — | `/tai-khoan` | `POST /webhooks/telegram` |
| DATA | P1 | UC-08 | FR-ING-001…008 | 06, 19 | `/admin` | — (job nền) |
| Cổng đối tác | HPT | UC-30 | FR-PTL-001…005 | 19 | — | — |

---

## 12. Chiến lược kiểm thử (tóm tắt)

Lượt CI gần nhất (`v0.6.0`): **79 test, tất cả đạt** (50 ở `app`, 15 ở `quote-engine`, 14 ở `domain`, `eta`, `insights`).

| Mức | Công cụ | Phạm vi | Tình trạng |
|---|---|---|---|
| Unit + property | `cargo test`, `proptest` | `quote-engine` (bất biến §3.2; số tiền tăng thì V không giảm trong cùng bậc), `eta` (ngày lễ, múi giờ), `insights`, `domain` | Có trong CI |
| Golden | `cargo test` | Bảng §3.4 | Có trong CI |
| Đối chứng thuật toán | `proptest` + vét cạn | F12: quy hoạch động trùng kết quả vét cạn với số tiền nhỏ | Có trong CI |
| Bộ đọc dữ liệu hãng | `cargo test` với đoạn HTML/JSON/XML mẫu | Từng hãng trong `scrape.rs`, `ingest.rs` | Có trong CI |
| Tích hợp HTTP | `#[sqlx::test]` với PostgreSQL thật | So sánh, bộ lọc, thu hồi giấy phép, cache, đăng nhập OTP, maker–checker, cảnh báo, link người nhận, phiếu PNG, giới hạn tần suất | Có trong CI |
| Giao diện | Một bước `grep` trong `ci.yml`; kiểm thử thủ công theo kịch bản | Cấm mã màu và bo góc ngoài quy chuẩn trong template, CSS | Phần tự động có trong CI |
| Hợp đồng API | So phản hồi thật với `openapi.yaml` | `/api/v1` | Làm tay ngày 23/12/2026; chưa có trong CI |
| Hiệu năng | `criterion`, `oha` | NFR-01, NFR-02 | Chưa làm |
| Bảo mật | `cargo audit`, checklist OWASP Top 10 | NFR-08, NFR-09 | Chưa làm |
| Người dùng | Thử nghiệm 5 nhiệm vụ + bảng hỏi SUS | NFR-12 | Chưa làm |

---

## 13. Phụ lục — Danh mục enum

| Enum | Giá trị |
|---|---|
| `PayInMethod` | `BANK_TRANSFER`, `DEBIT_CARD`, `CREDIT_CARD`, `CONVENIENCE_STORE`, `ATM_CASH`, `LOCAL_EWALLET` |
| `PayoutMethod` | `VN_BANK_ACCOUNT`, `MOMO`, `ZALOPAY`, `OTHER_EWALLET`, `CASH_PICKUP`, `HOME_DELIVERY` |
| `SpeedClass` | `INSTANT`, `SAME_DAY`, `ONE_TO_THREE_DAYS` |
| `FeeMode` | `DEDUCTED`, `ON_TOP` |
| `RateSource` | `PARTNER_FEED` (HPT), `PUBLIC_API`, `SCRAPE`, `MANUAL`, `SIMULATED` (chỉ chế độ demo) |
| `RateStatus` | `PUBLISHED`, `QUARANTINED`, `REJECTED` |
| `Freshness` | `FRESH`, `STALE` |
| `IneligibleReason` | `BELOW_MIN`, `ABOVE_MAX`, `NO_FEE_TIER`, `NO_RATE`, `NOT_FEASIBLE` |
| `EtaExplanation` | `NORMAL`, `AFTER_CUTOFF`, `SOURCE_NON_BUSINESS_DAY`, `PAYOUT_NEXT_BUSINESS_DAY` |
| `TrendLabel` | `VERY_GOOD`, `GOOD`, `NEUTRAL`, `POOR`, `VERY_POOR` |
| `AlertKind` | `MID_RATE_ABOVE`, `MID_RATE_BELOW`, `RECEIVE_AMOUNT_ABOVE`, `CHANGE_PCT_24H`, `TREND_VERY_GOOD` |
| `ChannelKind` | `TELEGRAM`, `EMAIL` (`LINE`, `ZALO`, `MESSENGER`: HPT) |
| `PromoKind` | `FEE_WAIVER`, `RATE_BOOST_ABS`, `RATE_BOOST_PCT`, `FIXED_BONUS_VND`, `CASHBACK` |
| `PromoOrigin` | `MANUAL`, `AUTO` |
| `ScamVerdict` | `LICENSED`, `NOT_FOUND` (`WARNING_OFFICIAL`, `WARNING_COMMUNITY`: HPT) |
| `Market` (HPT) | `JP`, `KR`, `TW`, `WEST` |
