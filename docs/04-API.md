# WISCHECK — TÀI LIỆU API

| Thuộc tính | Giá trị |
|---|---|
| Phiên bản API | v1 |
| Phiên bản tài liệu | 1.1 (đồ án tốt nghiệp) |
| Spec máy đọc | [openapi.yaml](openapi.yaml) (OpenAPI 3.1). Spec runtime được sinh bởi `utoipa` tại `/api/v1/openapi.json`; UI tại `/api/docs` (Scalar) |
| Triển khai | Binary `wischeck` (Rust, axum): phục vụ cả trang HTML và API trên cùng origin |
| Base URL | `https://<tên-miền-triển-khai>/api` (subdomain miễn phí của nền tảng hoặc tên miền sinh viên) · cục bộ `http://localhost:8080/api` |
| Phạm vi | **API nội bộ của web app** trong đồ án tốt nghiệp: dùng cho biểu đồ, kiểm thử tự động và làm hợp đồng giữa các thành viên. Không công bố cho bên thứ ba |
| Mức ưu tiên | Cột **GĐ**: **P1** lõi · **P2** mở rộng · **P3** tùy chọn · **HPT** hướng phát triển (không triển khai trong đồ án) |

---

## 1. Quy ước chung

### 1.1 Bề mặt API

| Tiền tố | Người dùng | Xác thực |
|---|---|---|
| `/v1/*` (công khai) | Web app (khách) | Không cần (có rate limit theo IP) |
| `/v1/me/*`, các thao tác ghi của thành viên | Web app (thành viên) | Cookie phiên `wc_session` (HttpOnly) + header `X-CSRF-Token` cho request ghi |
| `/v1/webhooks/telegram` | Máy chủ Telegram gọi vào | Header `X-Telegram-Bot-Api-Secret-Token` |
| `/admin/v1/*` | Web app (vai trò `ADMIN`, `DATA_OPS`) | Cookie phiên + kiểm tra vai trò |
| `/v1/partner-portal/*`, webhook LINE/Zalo/Messenger | — | **HPT** |

### 1.2 Định dạng dữ liệu
- JSON UTF-8, tên trường `snake_case`.
- **Tiền và tỷ giá luôn là chuỗi thập phân**, dấu chấm thập phân, không có dấu phân tách hàng nghìn: `"100000"`, `"171.30"`, `"0.0041"`. Phía server parse bằng `rust_decimal`. Client **không được** chuyển sang kiểu float để tính toán.
- Mã tiền tệ theo ISO 4217 (`JPY`, `VND`…), mã quốc gia theo ISO 3166-1 alpha-2.
- Thời gian dạng RFC 3339, UTC (`2027-05-10T03:15:00Z`). Một số trường có thêm bản `*_local` kèm offset để hiển thị.
- ID dạng ULID (`01J…`, 26 ký tự).
- Ngôn ngữ của các câu mô tả (`summary_text`, `explanation`) chọn theo header `Accept-Language` (mặc định `vi`).

### 1.3 Mã lỗi (RFC 9457 `application/problem+json`)

```json
{
  "type": "/errors/validation",
  "title": "Dữ liệu không hợp lệ",
  "status": 422,
  "code": "VALIDATION_FAILED",
  "detail": "amount phải lớn hơn 0",
  "errors": [{ "field": "amount", "code": "MIN", "message": "Phải lớn hơn 0" }],
  "trace_id": "4bf92f3577b34da6a3ce929d0e0e4736"
}
```

| HTTP | `code` | Khi nào |
|---|---|---|
| 400 | `BAD_REQUEST` | JSON hỏng, tham số sai kiểu |
| 401 | `UNAUTHENTICATED` | Chưa đăng nhập hoặc phiên hết hạn |
| 403 | `FORBIDDEN` | Không đủ quyền |
| 404 | `NOT_FOUND` | Không tìm thấy tài nguyên |
| 409 | `CONFLICT` | Trùng (ví dụ đánh giá thứ 2 trong 30 ngày), xung đột phiên bản |
| 410 | `GONE` | Link người nhận đã hết hạn/thu hồi |
| 422 | `VALIDATION_FAILED` | Vi phạm quy tắc kiểm tra dữ liệu |
| 422 | `LIMIT_EXCEEDED` | Vượt giới hạn nghiệp vụ (ví dụ > 10 cảnh báo) |
| 429 | `RATE_LIMITED` | Vượt rate limit; có header `Retry-After` |
| 503 | `DATA_UNAVAILABLE` | Không có tỷ giá/báo giá khả dụng |
| 500 | `INTERNAL` | Lỗi hệ thống |

Trong Rust, mọi handler trả `Result<T, ApiError>`, với `ApiError` implement `IntoResponse` để sinh problem+json.

### 1.4 Phân trang
Dùng con trỏ (cursor): `?limit=20&cursor=<opaque>`. Phản hồi có dạng:
```json
{ "data": [ ... ], "next_cursor": "eyJpZCI6IjAxSi4uLiJ9", "has_more": true }
```

### 1.5 Idempotency
Mọi `POST` tạo tài nguyên của thành viên chấp nhận header `Idempotency-Key` (UUID). *(Tùy chọn)* Server lưu kết quả 24 giờ trong bộ nhớ (`moka`); gửi lại cùng key thì nhận lại cùng phản hồi.

### 1.6 Rate limit
Header trả về: `RateLimit-Limit`, `RateLimit-Remaining`, `RateLimit-Reset`.

| Nhóm | Giới hạn |
|---|---|
| `POST /v1/quotes/compare`, `/v1/tools/*` | 60/phút/IP (khách), 120/phút/user |
| `GET` công khai | 600/phút/IP |
| `POST /v1/checks/scam` | 30/giờ/IP |
| `/v1/auth/otp/request` | 5/giờ/email, 20/giờ/IP |

### 1.7 Cache
- `GET` công khai trả `ETag` và `Cache-Control: public, max-age=30, stale-while-revalidate=60` (riêng tỷ giá dùng `max-age=60`).
- `POST /v1/quotes/compare` được cache phía server (FR-CAL-007); header `X-Data-Version` cho biết phiên bản dữ liệu.

### 1.8 Phiên bản
Thay đổi phá vỡ tương thích thì tạo `/v2`. Thêm trường mới không được coi là phá vỡ, nên client phải bỏ qua các trường lạ. Trước khi gỡ một endpoint, server gửi header `Deprecation` và `Sunset`.

---

## 2. Xác thực

### 2.1 OTP email
```
POST /v1/auth/otp/request   { "email": "user@example.com" }        → 202
POST /v1/auth/otp/verify    { "email": "...", "code": "123456" }  → 204 + Set-Cookie: wc_session=…
```

### 2.2 Google OAuth
```
GET  /v1/auth/oauth/google/start?redirect=/tai-khoan    → 302 tới Google (PKCE)
GET  /v1/auth/oauth/google/callback?code=&state=        → 302 về web + Set-Cookie: wc_session=…
```
Facebook, Zalo, LINE, Apple: **HPT**.

### 2.3 Phiên đăng nhập
```
GET  /v1/auth/csrf      → 200 { "csrf_token": "…" }   (cũng được nhúng sẵn trong thẻ <meta> của trang HTML)
POST /v1/auth/logout    → 204 (xóa phiên)
```
Cookie: `wc_session; HttpOnly; Secure; SameSite=Lax; Path=/`; hết hạn sau 30 ngày không hoạt động. Không dùng JWT/refresh token: web app cùng origin nên phiên phía server đơn giản hơn và dễ thu hồi.

---

## 3. Danh mục endpoint

> Cột **GĐ** là mức ưu tiên (P1/P2/P3/HPT). 🔓 công khai · 🔐 cần đăng nhập · 🛡️ admin · 🤝 đối tác.

### 3.1 Danh mục & nhà cung cấp

| Method | Path | Mô tả | Quyền | GĐ |
|---|---|---|---|---|
| GET | `/v1/corridors` | Danh sách hành lang đang hoạt động | 🔓 | P1 |
| GET | `/v1/providers` | Danh sách nhà cung cấp (lọc theo `corridor`) | 🔓 | P1 |
| GET | `/v1/providers/{slug}` | Hồ sơ nhà cung cấp, giấy phép, sản phẩm | 🔓 | P1 |

### 3.2 So sánh & tỷ giá

| Method | Path | Mô tả | Quyền | GĐ |
|---|---|---|---|---|
| POST | `/v1/quotes/compare` | So sánh thực nhận (F01, F02) | 🔓 | P1 |
| GET | `/v1/comparisons/{id}` | Lấy lại tham số lượt so sánh và tính lại với dữ liệu mới | 🔓 | P1 |
| GET | `/v1/out/{product_id}?cid=` | Click-out (302) | 🔓 | P1 |
| POST | `/v1/price-reports` | Báo sai giá | 🔓 | P1 |
| GET | `/v1/rates/mid?pair=JPY-VND` | Tỷ giá thị trường hiện tại | 🔓 | P1 |
| GET | `/v1/rates/mid/history?pair=&range=&interval=` | Lịch sử tỷ giá (F03) | 🔓 | P1 |
| GET | `/v1/rates/best-history?corridor=&range=` | Lịch sử tỷ giá kênh tốt nhất | 🔓 | P1 (S) |
| GET | `/v1/rates/trend?pair=&window=30d` | Nhãn xu hướng (F04) | 🔓 | P2 |

### 3.3 Công cụ

| Method | Path | Mô tả | Quyền | GĐ |
|---|---|---|---|---|
| POST | `/v1/tools/batch-vs-single` | Gộp đơn và gửi lẻ (F11) | 🔓 | P2 |
| POST | `/v1/tools/salary-convert` | Quy đổi lương & tăng ca (F20) | 🔓 | P2 |
| POST | `/v1/tools/split-transfer` | Tối ưu chia luồng (F12) | 🔓 | P2 |
| POST | `/v1/quote-cards` | Tạo phiếu so sánh PNG (F13) | 🔓 | P2 |
| GET | `/v1/insights/send-day?corridor=&amount=` | So với hôm qua + nhãn xu hướng (F07) | 🔓 | P3 |

### 3.4 Ưu đãi, hướng dẫn, kiểm tra

| Method | Path | Mô tả | Quyền | GĐ |
|---|---|---|---|---|
| GET | `/v1/promos?corridor=&provider=&new_customer=` | Danh sách ưu đãi (F06) | 🔓 | P3 |
| POST | `/v1/promos/{id}/feedback` | Báo mã dùng được/không | 🔓 | P3 |
| GET | `/v1/guides?provider=&country=` | Danh sách hướng dẫn eKYC (F09) | 🔓 | P3 |
| GET | `/v1/guides/{slug}` | Chi tiết hướng dẫn | 🔓 | P3 |
| POST | `/v1/checks/documents` | Máy kiểm tra hồ sơ (F16) | 🔓 | HPT |
| POST | `/v1/checks/scam` | Kiểm tra lừa đảo/giấy phép (F18) | 🔓 | P3 |
| POST | `/v1/scam-reports` | Báo cáo kênh đáng ngờ | 🔐 | HPT |

### 3.5 Đánh giá & cộng đồng — HPT

| Method | Path | Mô tả | Quyền | GĐ |
|---|---|---|---|---|
| GET | `/v1/providers/{slug}/reviews` | Danh sách đánh giá + chỉ số tổng hợp | 🔓 | HPT |
| POST | `/v1/providers/{slug}/reviews` | Viết đánh giá | 🔐 | HPT |
| POST | `/v1/reviews/{id}/proof-upload-url` | Lấy presigned URL để tải bằng chứng | 🔐 | HPT |
| POST | `/v1/reviews/{id}/proof` | Xác nhận đã tải, kích hoạt OCR | 🔐 | HPT |
| POST | `/v1/reviews/{id}/vote` | Bình chọn hữu ích | 🔐 | HPT |
| POST | `/v1/reviews/{id}/report` | Báo cáo vi phạm | 🔐 | HPT |
| GET | `/v1/community/questions?market=&tag=&q=` | Danh sách câu hỏi | 🔓 | HPT |
| POST | `/v1/community/questions` | Đặt câu hỏi | 🔐 | HPT |
| GET | `/v1/community/questions/{id}` | Câu hỏi + câu trả lời | 🔓 | HPT |
| POST | `/v1/community/questions/{id}/answers` | Trả lời | 🔐 | HPT |
| POST | `/v1/community/answers/{id}/vote` | Bình chọn | 🔐 | HPT |
| POST | `/v1/community/questions/{id}/accept/{answer_id}` | Chấp nhận câu trả lời | 🔐 | HPT |

### 3.6 Tài khoản & thông báo

| Method | Path | Mô tả | Quyền | GĐ |
|---|---|---|---|---|
| GET / PATCH / DELETE | `/v1/me` | Hồ sơ / cập nhật / xóa tài khoản | 🔐 | P2 |
| GET | `/v1/me/export` | Xuất dữ liệu cá nhân | 🔐 | P2 |
| GET | `/v1/me/channels` | Các kênh đã liên kết | 🔐 | P2 |
| POST | `/v1/me/channels/{kind}/link` | Tạo deeplink liên kết kênh | 🔐 | P2 |
| DELETE | `/v1/me/channels/{id}` | Hủy liên kết | 🔐 | P2 |
| POST | `/v1/me/channels/{id}/test` | Gửi tin thử | 🔐 | P2 |
| GET / POST | `/v1/me/alerts` | Danh sách / tạo cảnh báo (F05) | 🔐 | P2 |
| PATCH / DELETE | `/v1/me/alerts/{id}` | Sửa (bao gồm tạm dừng) / xóa | 🔐 | P2 |
| GET | `/v1/me/alerts/{id}/events` | Lịch sử kích hoạt | 🔐 | P2 |
| GET / POST | `/v1/me/reminders` | Nhắc nhở (F07) | 🔐 | P3 |
| PATCH / DELETE | `/v1/me/reminders/{id}` | | 🔐 | P3 |
| POST | `/v1/me/reminders/{id}/complete` | Đánh dấu đã gửi kỳ này | 🔐 | P3 |
| POST | `/v1/webhooks/telegram` | Webhook Telegram | chữ ký | P2 |
| POST | `/v1/webhooks/line` | Webhook LINE | chữ ký | HPT |
| POST | `/v1/webhooks/zalo` | Webhook Zalo OA | chữ ký | HPT |
| GET / POST | `/v1/webhooks/messenger` | Xác minh + webhook Messenger | chữ ký | HPT |

### 3.7 Người nhận (P3) & nhật ký gửi tiền (HPT)

| Method | Path | Mô tả | Quyền | GĐ |
|---|---|---|---|---|
| GET / POST | `/v1/me/recipient-links` | Danh sách / tạo link theo dõi (F14) | 🔐 | P3 |
| DELETE | `/v1/me/recipient-links/{id}` | Thu hồi | 🔐 | P3 |
| GET | `/v1/r/{token}` | Dữ liệu cho trang người nhận | 🔓 (token) | P3 |
| POST | `/v1/r/{token}/received` | Người nhận xác nhận đã nhận | 🔓 (token) | P3 |
| GET / POST / PATCH / DELETE | `/v1/me/transfers*`, `/v1/me/dependents*` | Nhật ký gửi tiền, người phụ thuộc (F15) | 🔐 | HPT |
| GET | `/v1/me/tax/summary`, `/v1/me/tax/deadlines`, `/v1/me/transfers/export` | Hồ sơ thuế (F15) | 🔐 | HPT |

### 3.8 Admin (`/admin/v1`) 🛡️ · P1 (trừ các nhóm ghi HPT)

| Nhóm | Endpoint chính | Vai trò |
|---|---|---|
| Nhà cung cấp | `GET/POST /providers`, `GET/PATCH /providers/{id}` | DATA_OPS |
| Giấy phép | `GET/POST /providers/{id}/licenses`, `PATCH /licenses/{id}` | DATA_OPS |
| Sản phẩm | `GET/POST /products`, `PATCH /products/{id}` | DATA_OPS |
| Biểu phí | `POST /products/{id}/fee-schedules` (tạo phiên bản), `POST /fee-schedules/{id}/approve` | DATA_OPS (maker), ADMIN (checker) |
| Tỷ giá thủ công | `POST /products/{id}/rates`, `POST /provider-rates/{id}/approve`, `GET /provider-rates?status=QUARANTINED` | DATA_OPS |
| Thu thập | `GET /ingest/sources`, `POST /ingest/sources/{id}/run`, `GET /ingest/runs?source=` | DATA_OPS |
| Ngày lễ | `GET/POST /holidays`, `POST /holidays/import` (CSV) | DATA_OPS |
| Ưu đãi | `GET/POST /promos`, `PATCH /promos/{id}` | DATA_OPS |
| Báo sai giá | `GET /price-reports`, `PATCH /price-reports/{id}` | DATA_OPS |
| Kiểm duyệt (HPT) | `GET /moderation/queue?type=review\|question\|answer\|scam_report`, `POST /moderation/{type}/{id}/decision` | MODERATOR |
| Nội dung | `GET/POST /guides` (P3), `GET/POST /overtime-rules` (P2); `/doc-rules`, `/tax-rules` (HPT) | ADMIN |
| Báo cáo | `GET /reports/funnel`, `GET /reports/data-freshness`, `GET /reports/accuracy` | ADMIN |
| Chế độ demo | `POST /demo/scenarios/{name}/run` (ví dụ `cross-threshold`, `trend-up`) — chỉ khi `DEMO_MODE=true` | ADMIN |
| Kiểm toán | `GET /audit-logs?entity=&actor=` | ADMIN |

### 3.9 Cổng đối tác trong web app (`/v1/partner-portal`) 🤝 · HPT

| Method | Path | Mô tả |
|---|---|---|
| GET | `/v1/partner-portal/products` | Sản phẩm của nhà cung cấp mình |
| POST | `/v1/partner-portal/fee-proposals` | Đề xuất biểu phí/ưu đãi mới (chờ Data Ops duyệt) |
| GET | `/v1/partner-portal/stats?from=&to=` | Lượt hiển thị, thứ hạng trung bình, click-out (tổng hợp) |
| GET | `/v1/partner-portal/reviews?status=unreplied` | Đánh giá về nhà cung cấp mình |
| POST / PATCH | `/v1/partner-portal/reviews/{id}/reply` | Phản hồi đánh giá (sửa được trong 24 giờ) |

> Dữ liệu tỷ giá/phí từ đối tác: worker của Wischeck **kéo** từ feed do đối tác cung cấp; không có endpoint nhận dữ liệu đẩy vào.

---

## 4. Chi tiết endpoint chính

### 4.1 `POST /v1/quotes/compare` — So sánh thực nhận

**Request**
```json
{
  "corridor": "JP-VN-JPY-VND",
  "mode": "SEND",
  "amount": "100000",
  "filters": {
    "pay_in": ["BANK_TRANSFER", "CONVENIENCE_STORE"],
    "payout": ["VN_BANK_ACCOUNT", "MOMO"],
    "speed": []
  },
  "apply_promos": false,
  "at": null
}
```

| Trường | Kiểu | Bắt buộc | Mô tả |
|---|---|---|---|
| `corridor` | string | ✔ | Mã hành lang |
| `mode` | `SEND` \| `RECEIVE` | ✔ | `SEND`: `amount` là ngoại tệ người gửi bỏ ra; `RECEIVE`: `amount` là VND muốn nhận |
| `amount` | decimal string | ✔ | > 0; số chữ số thập phân theo loại tiền |
| `filters.pay_in[]` | `PayInMethod[]` | | Rỗng = tất cả |
| `filters.payout[]` | `PayoutMethod[]` | | |
| `filters.speed[]` | `SpeedClass[]` | | |
| `apply_promos` | bool | | Mặc định `false` |
| `at` | RFC 3339 | | Thời điểm giả định để tính ETA (mặc định là hiện tại) |

**Response 200**
```json
{
  "comparison_id": "01JZ8Q4V6S3K9W2C0X7HBDN5TE",
  "corridor": "JP-VN-JPY-VND",
  "mode": "SEND",
  "amount": "100000",
  "source_currency": "JPY",
  "target_currency": "VND",
  "mid_rate": {
    "rate": "172.00", "source": "fx_primary",
    "captured_at": "2027-05-10T03:10:00Z", "stale": false
  },
  "benchmark_receive": "17200000",
  "bank_reference": {
    "bank": "Vietcombank", "rate_kind": "BUY_TRANSFER", "rate": "157.03",
    "captured_at": "2027-05-10T03:00:00Z", "receive_amount": "15703000", "pay_amount": null
  },
  "hidden_count": 2,
  "data_version": 48211,
  "results": [
    {
      "rank": 1,
      "product_id": "01JZ7…B",
      "provider": { "slug": "app-b", "name": "App B", "logo_url": "/static/logos/app-b.png", "licensed": true },
      "pay_in_method": "BANK_TRANSFER",
      "payout_method": "VN_BANK_ACCOUNT",
      "eligible": true,
      "ineligible_reason": null,
      "pay_amount": "100000",
      "converted_amount": "99020",
      "fee": "980",
      "fee_mode": "DEDUCTED",
      "payout_fee_vnd": "0",
      "rate": "171.30",
      "receive_amount": "16962126",
      "delta_vs_best": "0",
      "cost": {
        "fee_cost_vnd": "168560",
        "fx_markup_vnd": "69314",
        "total_cost_vnd": "237874",
        "markup_pct": "0.4070",
        "total_cost_pct": "1.3830"
      },
      "summary_text": "Phí 980¥ (~169.000đ) và tỷ giá thấp hơn thị trường 0,41% (~69.000đ). Tổng bạn mất ~238.000đ.",
      "eta": {
        "speed_class": "INSTANT",
        "earliest": "2027-05-10T03:20:00Z",
        "latest": "2027-05-10T03:40:00Z",
        "delayed_by_holiday": false,
        "explanation_code": "NORMAL"
      },
      "freshness": { "status": "FRESH", "source": "PARTNER_FEED", "captured_at": "2027-05-10T03:00:00Z" },
      "promo": null,
      "under_review": false,
      "click_out_url": "/api/v1/out/01JZ7…B?cid=01JZ8Q4V6S3K9W2C0X7HBDN5TE"
    },
    {
      "rank": 2,
      "product_id": "01JZ7…A",
      "provider": { "slug": "app-a", "name": "App A", "logo_url": "…", "licensed": true },
      "fee": "0",
      "rate": "169.42",
      "receive_amount": "16942000",
      "delta_vs_best": "-20126",
      "cost": {
        "fee_cost_vnd": "0", "fx_markup_vnd": "258000", "total_cost_vnd": "258000",
        "markup_pct": "1.5000", "total_cost_pct": "1.5000"
      },
      "summary_text": "Phí 0đ nhưng tỷ giá thấp hơn thị trường 1,5%, thực tế bạn mất ~258.000đ."
    }
  ],
  "sponsored": [],
  "disclaimer": "Số tiền thực nhận là ước tính theo dữ liệu tại thời điểm cập nhật. Vui lòng kiểm tra lại trên ứng dụng trước khi xác nhận."
}
```
> Ví dụ rút gọn: kết quả thứ 2 chỉ liệt kê các trường khác biệt. Phản hồi thực tế luôn đủ trường như kết quả thứ 1.

**Lỗi:** `422 VALIDATION_FAILED` (amount sai), `404 NOT_FOUND` (corridor), `503 DATA_UNAVAILABLE` (không có sản phẩm nào có dữ liệu hợp lệ).

**Sketch handler (axum + utoipa):**
```rust
#[utoipa::path(
    post, path = "/v1/quotes/compare", tag = "quotes",
    request_body = CompareRequest,
    responses((status = 200, body = CompareResponse), (status = 422, body = Problem))
)]
pub async fn compare(
    State(app): State<AppState>,
    session: AnonSession,
    Json(req): Json<CompareRequest>,
) -> Result<Json<CompareResponse>, ApiError> {
    req.validate()?;
    let corridor = app.catalog.corridor(&req.corridor).await?;
    let key = CompareCacheKey::new(&req, app.data_version().await?);
    if let Some(hit) = app.cache.get(&key).await? {
        return Ok(Json(hit.with_new_id(app.comparisons.record(&req, &session).await?)));
    }
    let snapshot = app.catalog.products_snapshot(&corridor, Utc::now()).await?; // BR-02, BR-06
    let mid = app.rates.mid_for(&corridor).await?;                              // BR-05
    let quotes = quote_engine::compare(&req.into_input(), &snapshot, mid.as_ref()); // pure
    let resp = CompareResponse::from_quotes(quotes, &app.eta, req.at)?;
    app.cache.put(&key, &resp, Duration::from_secs(60)).await?;
    Ok(Json(resp.with_new_id(app.comparisons.record(&req, &session).await?)))
}
```

### 4.2 `GET /v1/rates/mid/history`

`GET /v1/rates/mid/history?pair=JPY-VND&range=30d&interval=1d`

```json
{
  "pair": "JPY-VND",
  "range": "30d",
  "interval": "1d",
  "stats": { "min": "168.90", "max": "173.40", "avg": "170.62", "current": "172.00", "current_vs_avg_pct": "0.81" },
  "points": [
    { "t": "2027-04-10T16:59:59Z", "rate": "169.80" },
    { "t": "2027-04-11T16:59:59Z", "rate": null },
    { "t": "2027-04-12T16:59:59Z", "rate": "170.05" }
  ],
  "source": "fx_primary"
}
```

### 4.3 `GET /v1/rates/trend`

`GET /v1/rates/trend?pair=JPY-VND&window=30d`

```json
{
  "pair": "JPY-VND",
  "window": "30d",
  "label": "VERY_GOOD",
  "percentile": "0.87",
  "deviation_pct": "0.81",
  "headline": "Tỷ giá hôm nay cao hơn 87% số ngày trong 30 ngày qua.",
  "disclaimer": "Dựa trên dữ liệu quá khứ, không phải dự báo. Tỷ giá có thể tiếp tục biến động.",
  "computed_at": "2027-05-10T03:10:00Z"
}
```
Nếu dữ liệu chưa đủ (BR-13) thì trả `label: null` và `reason: "INSUFFICIENT_DATA"`.

### 4.4 `POST /v1/tools/batch-vs-single`

```json
// Request
{ "corridor": "JP-VN-JPY-VND", "total_amount": "1200000", "period_months": 12,
  "frequencies": [12, 6, 4], "filters": { "payout": ["VN_BANK_ACCOUNT"] } }

// Response
{
  "assumption": "Tỷ giá không đổi trong suốt kỳ",
  "options": [
    { "transfers": 12, "amount_each": "100000", "best_provider": "app-b", "cost_each_vnd": "237874", "total_cost_vnd": "2854488", "saving_vs_baseline_vnd": "0" },
    { "transfers": 6,  "amount_each": "200000", "best_provider": "app-b", "cost_each_vnd": "307874", "total_cost_vnd": "1847244", "saving_vs_baseline_vnd": "1007244" },
    { "transfers": 4,  "amount_each": "300000", "best_provider": "…",     "cost_each_vnd": "…",      "total_cost_vnd": "…",       "saving_vs_baseline_vnd": "…" }
  ],
  "warnings": ["Gửi thưa hơn nghĩa là người nhà nhận tiền thưa hơn và bạn chịu rủi ro tỷ giá trong thời gian giữ tiền."]
}
```

### 4.5 `POST /v1/tools/split-transfer` (P2)

```json
// Request
{ "corridor": "JP-VN-JPY-VND", "amount": "2000000", "max_parts": 3,
  "filters": { "payout": ["VN_BANK_ACCOUNT"] }, "apply_promos": true }

// Response
{
  "single_best": { "product_id": "01J…", "provider": "app-x", "receive_amount": "339100000" },
  "plans": [
    {
      "parts": [
        { "product_id": "01J…", "provider": "app-b", "amount": "1000000", "receive_amount": "171125000" },
        { "product_id": "01J…", "provider": "app-d", "amount": "1000000", "receive_amount": "170480000" }
      ],
      "total_receive": "341605000",
      "gain_vs_single": "2505000"
    }
  ],
  "suggest_split": true,
  "warnings": ["Chuẩn bị giấy tờ chứng minh nguồn tiền cho từng giao dịch.", "Không chia nhỏ giao dịch nhằm né quy định báo cáo."],
  "computation_ms": 18
}
```

### 4.6 `POST /v1/tools/salary-convert`

```json
// Request
{ "country": "JP", "currency": "JPY", "base_hourly": "1200",
  "regular_hours": "160",
  "overtime": [ { "kind": "REGULAR_OT", "hours": "20" }, { "kind": "LATE_NIGHT", "hours": "8" } ],
  "multipliers_override": null, "bonus": "0", "corridor": "JP-VN-JPY-VND" }

// Response
{ "gross": "234000", "breakdown": [ … ], "gross_vnd_mid": "40248000",
  "best_receive_vnd": "39710000", "best_provider": "app-b",
  "note": "Số tiền trước thuế và bảo hiểm, chỉ mang tính tham khảo." }
```

### 4.7 `POST /v1/quote-cards`

```json
// Request
{ "comparison_id": "01JZ8Q4V6S3K9W2C0X7HBDN5TE", "product_id": "01JZ7…B", "recipient_label": "Mẹ" }
// Response 201
{ "image_url": "/c/01JZ8Q4V6S3K9W2C0X7HBDN5TE/card.png?product=01JZ7…B", "share_url": "/c/01JZ8Q4V6S3K9W2C0X7HBDN5TE",
  "width": 1080, "height": 1350, "expires_at": "2027-06-09T03:12:00Z" }
```

### 4.8 Cảnh báo tỷ giá — `POST /v1/me/alerts` 🔐

```json
// Request (ngưỡng tỷ giá)
{ "kind": "MID_RATE_ABOVE", "pair": "JPY-VND", "params": { "threshold": "172.00" },
  "channel_ids": ["01JZ…TG", "01JZ…LINE"], "mode": "RECURRING",
  "quiet_hours": { "start": "23:00", "end": "07:00" } }

// Request (ngưỡng thực nhận)
{ "kind": "RECEIVE_AMOUNT_ABOVE", "pair": "JPY-VND",
  "params": { "corridor": "JP-VN-JPY-VND", "send_amount": "100000", "min_receive": "17300000",
              "product_ids": [], "filters": { "payout": ["VN_BANK_ACCOUNT"] } },
  "channel_ids": ["01JZ…ZALO"], "mode": "ONCE" }

// Response 201
{ "id": "01JZA…", "kind": "MID_RATE_ABOVE", "status": "ACTIVE", "armed": true,
  "created_at": "2027-05-12T10:00:00Z", "last_triggered_at": null, "...": "..." }
```
Lỗi: `422 LIMIT_EXCEEDED` khi đã có 10 cảnh báo đang hoạt động; `422 VALIDATION_FAILED` khi `channel_ids` có kênh chưa `CONNECTED`.

**Nội dung tin mẫu (Telegram/LINE/Zalo):**
```
🔔 Tỷ giá Yên đã đạt ngưỡng của bạn
1 JPY = 172,05đ (≥ 172,00)
Gửi 100.000¥ → nhiều nhất 16.967.000đ qua App B
Xem so sánh: https://<domain>/s?c=JP-VN-JPY-VND&a=100000
Trả lời TẮT để tạm dừng cảnh báo này.
```

### 4.9 Liên kết kênh — `POST /v1/me/channels/{kind}/link` 🔐

```json
// Response 201
{ "kind": "TELEGRAM", "deeplink": "https://t.me/wischeck_bot?start=lk_8Jf2kQ…",
  "qr_png_url": "/api/v1/me/channels/qr/lk_8Jf2kQ….png", "expires_at": "2027-05-12T10:15:00Z" }
```
Khi webhook nhận `/start lk_8Jf2kQ…` thì kênh chuyển sang `CONNECTED` và bot gửi tin xác nhận. Client có thể poll `GET /v1/me/channels` (hoặc dùng SSE `GET /v1/me/channels/stream`) để cập nhật UI.

### 4.10 `POST /v1/checks/scam` (P3)

```json
// Request
{ "query": "Đổi yên giá cao uy tín - Page ABC", "type": "AUTO" }

// Response
{
  "detected_type": "ORG_NAME",
  "verdict": "NOT_FOUND",
  "matches": [],
  "community_reports": { "count": 4, "verified": false },
  "reasons": [
    "Không tìm thấy trong danh sách tổ chức được cấp phép chuyển tiền tại Nhật Bản.",
    "Có 4 báo cáo từ người dùng (chưa xác minh)."
  ],
  "education": [
    { "slug": "chuyen-tien-tay-ba-rui-ro", "title": "Vì sao chuyển tiền 'tay ba' có thể khiến tài khoản ở Việt Nam bị phong tỏa?" }
  ],
  "safe_alternatives_url": "https://<domain>/s?c=JP-VN-JPY-VND"
}
```

### 4.11 Recipient View (P3)

```json
// POST /v1/me/recipient-links 🔐
{ "product_id": "01JZ7…B", "submitted_at": "2027-06-19T12:00:00Z",
  "expected_vnd": "16962000", "show_amount": true, "recipient_label": "Mẹ", "ttl_days": 7 }
// 201
{ "id": "01JZB…", "url": "https://<domain>/r/3kT9xQ…", "expires_at": "2027-06-26T12:00:00Z" }

// GET /v1/r/3kT9xQ… 🔓
{
  "recipient_label": "Mẹ",
  "provider": { "name": "App B", "logo_url": "…" },
  "amount_vnd": "16962000",
  "timeline": [
    { "step": "SENT", "at": "2027-06-19T12:00:00Z", "done": true },
    { "step": "PROCESSING", "done": true },
    { "step": "EXPECTED_ARRIVAL", "earliest": "2027-06-21T01:00:00Z", "latest": "2027-06-21T03:00:00Z", "done": false }
  ],
  "explanation": "Hôm nay thứ Bảy, kênh này thường giải ngân vào sáng thứ Hai.",
  "estimated_notice": "Thời gian ước tính, không phải trạng thái thật từ nhà cung cấp.",
  "received_at": null
}
// POST /v1/r/3kT9xQ…/received → 204 (thông báo cho người gửi)
// Link hết hạn/thu hồi → 410 GONE
```

### 4.12 Cổng đối tác — `POST /v1/partner-portal/reviews/{id}/reply` 🤝 · HPT

```json
// Request
{ "body": "Cảm ơn anh đã phản hồi. Bộ phận CSKH tiếng Việt sẽ liên hệ để hỗ trợ." }
// 201
{ "review_id": "01JZC…", "reply": "Cảm ơn anh…", "editable_until": "2027-09-02T10:00:00Z" }
```
Lỗi: `403 FORBIDDEN` khi đánh giá không thuộc nhà cung cấp của tài khoản; `409 CONFLICT` khi đã có phản hồi (dùng `PATCH` để sửa trong 24 giờ).

---

## 5. Kiểm thử hợp đồng
- `xtask openapi` sinh `target/openapi.json` từ `utoipa`; CI so sánh với `docs/openapi.yaml` (sau khi chuẩn hóa) và báo lỗi nếu lệch.
- `schemathesis run docs/openapi.yaml --base-url=$STAGING` chạy mỗi đêm.
- Trang HTML (Askama) và JSON API gọi chung lớp service, nên kết quả hai bên luôn nhất quán. `openapi.yaml` là hợp đồng giữa các thành viên nhóm và là phụ lục của báo cáo đồ án.
