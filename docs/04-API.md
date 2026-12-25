# WISCHECK — TÀI LIỆU API

| Thuộc tính | Giá trị |
|---|---|
| Phiên bản API | v1 |
| Phiên bản tài liệu | 1.2 (đồ án hết môn), theo bản `v0.6.0`, cập nhật 23/12/2026 |
| Địa chỉ | `https://wischeck.tech/api/v1/…` · cục bộ: `http://localhost:8080/api/v1/…` |
| Spec máy đọc | [openapi.yaml](openapi.yaml) (OpenAPI 3.1, viết tay) |
| Triển khai | Binary `wischeck` (Rust, axum): phục vụ cả trang HTML và API trên cùng origin |
| Tài liệu liên quan | [02-URD.md](02-URD.md) · [03-SRS.md](03-SRS.md) |

Wischeck có **12 endpoint JSON đang chạy** ([§3](#3-danh-mục-endpoint-json), chi tiết ở [§4](#4-chi-tiết-endpoint)). Các chức năng cần đăng nhập, ưu đãi, hướng dẫn và quản trị hiện chỉ có dạng trang HTML ([§5](#5-trang-html)). API JSON cho những phần đó mới là dự kiến ([§6](#6-phần-dự-kiến-chưa-có)).

---

## 1. Quy ước chung

### 1.1 Phạm vi
- API **nội bộ**: dùng cho biểu đồ trên trang web, kiểm thử tự động và báo cáo đồ án. Không công bố cho bên thứ ba, không cam kết tương thích ngược.
- Cùng origin với trang web, không bật CORS.
- Các endpoint JSON đang chạy đều công khai, không cần đăng nhập. Riêng webhook Telegram cần mã bí mật.

### 1.2 Định dạng dữ liệu
| Loại | Quy ước | Ví dụ |
|---|---|---|
| Số tiền, tỷ giá | **Chuỗi thập phân**, không dùng số JSON. Có thể có số 0 ở cuối, nên so sánh bằng kiểu thập phân, không so chuỗi | `"100000"`, `"160.984000"` |
| Số tiền gửi lên | Nhận cả cách viết Việt Nam; > 0 và ≤ 10⁹ | `"100000"` hoặc `"100.000"` |
| Phần trăm (`*_pct`) | Chuỗi, đơn vị phần trăm | `"0.8701"` = 0,8701% |
| Thời gian | ISO 8601, UTC | `"2026-12-23T15:57:51.718780Z"` |
| Ngày (biểu đồ) | `YYYY-MM-DD`, theo giờ Việt Nam | `"2026-12-23"` |
| Mã định danh | UUID | `"8e263239-c9b1-44a1-ab91-b213c78fc001"` |
| Mã hành lang | `<nước gửi>-<nước nhận>-<tiền gửi>-<tiền nhận>` | `JP-VN-JPY-VND`, `KR-VN-KRW-VND`, `CN-VN-CNY-VND` |
| Cặp tiền | `<tiền gửi>-<tiền nhận>` | `JPY-VND` |

Request có body phải gửi `Content-Type: application/json`. Thông báo và câu mô tả luôn bằng tiếng Việt.

### 1.3 Lỗi (RFC 9457, `application/problem+json`)

```json
{
  "type": "/errors/validation",
  "title": "Dữ liệu không hợp lệ",
  "status": 422,
  "code": "VALIDATION_FAILED",
  "detail": "Số tiền không hợp lệ.",
  "errors": [
    { "field": "amount", "code": "FORMAT", "message": "Số tiền không hợp lệ." }
  ]
}
```

| HTTP | `code` | Khi nào |
|---|---|---|
| 404 | `NOT_FOUND` | Không có hành lang, cặp tiền, sản phẩm; nhà cung cấp chưa có giấy phép được kiểm chứng |
| 422 | `VALIDATION_FAILED` | Tham số sai; `errors[]` nêu từng trường |
| 429 | `RATE_LIMITED` | Vượt giới hạn tần suất; kèm header `Retry-After` (giây) |
| 500 | `INTERNAL` | Lỗi hệ thống |
| 503 | `DATA_UNAVAILABLE` | Không kênh nào của hành lang tính được với số tiền này (hết dữ liệu, hoặc ngoài hạn mức của mọi kênh) và không có kênh nào bị bộ lọc ẩn |

Hai trường hợp **không** theo định dạng trên:
- Body không phải JSON hợp lệ, thiếu trường hoặc sai kiểu: do framework trả, dạng `text/plain`, mã 400, 415 hoặc 422.
- Đường dẫn không tồn tại: 404 kèm trang HTML.

### 1.4 Giới hạn tần suất
Tính theo IP, cửa sổ 1 phút (NFR-13):

| Nhóm | Giới hạn |
|---|---|
| `POST /quotes/compare`, `POST /tools/*`, mọi request ghi, trang `/so-sanh`, `/cong-cu/*`, ảnh phiếu | 60 request/phút |
| Các GET còn lại | 600 request/phút |
| `/static/*`, `/healthz` | Không giới hạn |

### 1.5 Cache
- Kết quả so sánh được máy chủ giữ 60 giây và bị xóa ngay khi có tỷ giá, biểu phí hoặc thay đổi mới trong trang quản trị. Mỗi lần gọi vẫn có `comparison_id` riêng.
- `GET /rates/mid/history` trả `Cache-Control: public, max-age=60`. Các endpoint khác không đặt header cache.

---

## 2. Xác thực

Không có endpoint JSON cho đăng nhập. Người dùng đăng nhập trên trang HTML:

| Bước | Chi tiết |
|---|---|
| OTP email | `/dang-nhap` → nhập email → nhập mã 6 số. Mã sống 10 phút, sai tối đa 5 lần, tối đa 5 mã/giờ/email |
| Google | `/dang-nhap/google`, OAuth 2.0 + PKCE. Cùng email với OTP thì chung tài khoản |
| Phiên | Cookie `wc_session` (`HttpOnly; Secure; SameSite=Lax`), hết hạn sau 30 ngày kể từ lúc đăng nhập. CSDL chỉ lưu mã băm của token |
| CSRF | Mọi form gửi trường ẩn `csrf` khớp với cookie `wc_csrf` |
| Vai trò | `MEMBER`, `DATA_OPS`, `ADMIN`. Trang `/admin` chỉ mở cho hai vai trò sau |

Từ `v0.6.0`, tài khoản thành viên **tắt mặc định** (`ACCOUNTS_ENABLED=false`): chỉ quản trị viên đăng nhập được, bắt đầu từ `/admin`.

---

## 3. Danh mục endpoint JSON

Đường dẫn dưới đây nối sau `/api/v1`.

| Method | Đường dẫn | Mô tả | Mức | Tính năng |
|---|---|---|---|---|
| GET | [`/corridors`](#41-get-corridors) | Hành lang đang hoạt động | P1 | F01 |
| GET | [`/providers?corridor=`](#42-get-providers-và-get-providersslug) | Nhà cung cấp có giấy phép | P1 | F10 |
| GET | [`/providers/{slug}`](#42-get-providers-và-get-providersslug) | Hồ sơ và giấy phép | P1 | F10 |
| POST | [`/quotes/compare`](#43-post-quotescompare) | So sánh thực nhận | P1 | F01, F02 |
| GET | [`/out/{product_id}?cid=`](#44-get-outproduct_id) | Ghi nhận click-out, chuyển hướng 302 | P1 | F01 |
| GET | [`/rates/mid?pair=`](#45-get-ratesmid) | Tỷ giá thị trường mới nhất | P1 | F03 |
| GET | [`/rates/mid/history?pair=&range=`](#46-get-ratesmidhistory) | Tỷ giá theo ngày cho biểu đồ | P1 | F03 |
| GET | [`/rates/trend?pair=&window=`](#47-get-ratestrend) | Nhãn "Gửi ngay hay chờ" | P2 | F04 |
| POST | [`/tools/batch-vs-single`](#48-post-toolsbatch-vs-single) | Gộp đơn hay gửi lẻ | P2 | F11 |
| POST | [`/tools/split-transfer`](#49-post-toolssplit-transfer) | Chia luồng khoản lớn | P2 | F12 |
| POST | [`/tools/salary-convert`](#410-post-toolssalary-convert) | Quy đổi lương và tăng ca | P2 | F20 |
| POST | [`/webhooks/telegram`](#411-post-webhookstelegram) | Nhận tin từ bot Telegram | P2 | NTF |

Ngoài `/api/v1` còn có `GET /healthz`: trả 200 khi máy chủ và CSDL hoạt động, dùng cho script cài đặt và giám sát.

---

## 4. Chi tiết endpoint

Ví dụ phản hồi lấy từ https://wischeck.tech lúc 23:04 ngày 23/12/2026 (giờ Việt Nam). Tỷ giá và phí thay đổi theo giờ, nên gọi lại sẽ ra số khác.

### 4.1 `GET /corridors`

```json
{
  "data": [
    { "code": "JP-VN-JPY-VND", "source_country": "JP", "source_currency": "JPY", "target_currency": "VND", "default_amount": "100000.000000" },
    { "code": "KR-VN-KRW-VND", "source_country": "KR", "source_currency": "KRW", "target_currency": "VND", "default_amount": "1000000.000000" },
    { "code": "CN-VN-CNY-VND", "source_country": "CN", "source_currency": "CNY", "target_currency": "VND", "default_amount": "5000.000000" }
  ]
}
```

### 4.2 `GET /providers` và `GET /providers/{slug}`

`GET /providers?corridor=JP-VN-JPY-VND` trả `data[]`, mỗi phần tử gồm `id`, `slug`, `name`, `legal_name`, `website_url`, `vi_support`. Bỏ `corridor` thì trả mọi nhà cung cấp có giấy phép.

`GET /providers/dcom`:
```json
{
  "id": "2ff1f1e5-2ccd-4675-8164-5c5d487d8e7b",
  "slug": "dcom",
  "name": "DCOM",
  "legal_name": "D. Communications, Inc. (株式会社ディコミュニケーションズ)",
  "website_url": "https://sendmoney.co.jp/vi",
  "vi_support": "",
  "licenses": [
    {
      "country": "JP",
      "regulator": "Hokuriku Local Finance Bureau (北陸財務局)",
      "license_type": "Funds Transfer Service Provider (資金移動業)",
      "license_no": "北陸財務局長 第00001号",
      "status": "VERIFIED",
      "verified_at": "2026-12-22T14:48:12.078296Z",
      "source_url": "https://sendmoney.co.jp/jp/about-us"
    }
  ],
  "licensed": true
}
```
Nhà cung cấp chưa có giấy phép `VERIFIED` thì trả 404 (BR-02). Sản phẩm và hạn mức xem ở trang `/nha-cung-cap/{slug}`.

### 4.3 `POST /quotes/compare`

**Request**

| Trường | Kiểu | Bắt buộc | Mô tả |
|---|---|---|---|
| `corridor` | chuỗi | Có | Mã hành lang |
| `mode` | `SEND` \| `RECEIVE` | Không (mặc định `SEND`) | `SEND`: `amount` là ngoại tệ bỏ ra. `RECEIVE`: `amount` là số VND muốn người nhà nhận |
| `amount` | chuỗi | Có | Xem §1.2 |
| `filters.pay_in[]` | enum | Không | `BANK_TRANSFER`, `DEBIT_CARD`, `CREDIT_CARD`, `CONVENIENCE_STORE`, `ATM_CASH`, `LOCAL_EWALLET` |
| `filters.payout[]` | enum | Không | `VN_BANK_ACCOUNT`, `MOMO`, `ZALOPAY`, `OTHER_EWALLET`, `CASH_PICKUP`, `HOME_DELIVERY` |
| `filters.speed[]` | enum | Không | `INSTANT`, `SAME_DAY`, `ONE_TO_THREE_DAYS`, theo ETA lúc gọi |
| `apply_promos` | boolean | Không (mặc định `false`) | Tính cả ưu đãi đang chạy, mỗi kênh tối đa 1 ưu đãi |

Trong cùng một nhóm lọc là HOẶC, giữa các nhóm là VÀ.

```bash
curl -s https://wischeck.tech/api/v1/quotes/compare \
  -H 'Content-Type: application/json' \
  -d '{"corridor":"JP-VN-JPY-VND","mode":"SEND","amount":"100000"}'
```

**Phản hồi 200** (rút gọn, chỉ giữ kết quả đứng đầu):
```json
{
  "comparison_id": "bc659e72-5aea-4aa8-b129-77d17f0b4c10",
  "corridor": "JP-VN-JPY-VND",
  "mode": "SEND",
  "amount": "100000",
  "source_currency": "JPY",
  "target_currency": "VND",
  "mid_rate": {
    "pair": "JPY-VND", "rate": "160.984000", "source": "wise.com (tỷ giá thị trường)",
    "captured_at": "2026-12-23T15:57:51.718780Z", "stale": false
  },
  "benchmark_receive": "16098400",
  "bank_reference": {
    "bank": "Vietcombank", "rate_kind": "BUY_TRANSFER", "rate": "156.700000",
    "captured_at": "2026-12-23T15:47:02Z", "receive_amount": "15670000", "pay_amount": null
  },
  "hidden_count": 0,
  "results": [
    {
      "rank": 1,
      "product_id": "8e263239-c9b1-44a1-ab91-b213c78fc001",
      "provider": { "slug": "brastel", "name": "Brastel Remit", "licensed": true, "logo_url": "/static/img/providers/brastel.png" },
      "pay_in_method": "BANK_TRANSFER",
      "payout_method": "VN_BANK_ACCOUNT",
      "eligible": true,
      "ineligible_reason": null,
      "pay_amount": "100000",
      "converted_amount": "99120",
      "fee": "880",
      "fee_mode": "ON_TOP",
      "payout_fee_vnd": "0",
      "rate": "161.000000",
      "receive_amount": "15958320",
      "delta_vs_best": "0",
      "cost": {
        "fee_cost_vnd": "141665.920000",
        "fx_markup_vnd": "-1585.920000",
        "total_cost_vnd": "140080.000000",
        "markup_pct": "-0.0099",
        "total_cost_pct": "0.8701"
      },
      "summary_text": "Phí 880 ¥ và tỷ giá tốt hơn thị trường 0,01%. Tổng chi phí ~140.080 đ.",
      "eta": {
        "speed_class": "ONE_TO_THREE_DAYS",
        "earliest": "2026-12-24T01:00:00Z",
        "latest": "2026-12-25T01:00:00Z",
        "delayed_by_holiday": true,
        "explanation_code": "PAYOUT_NEXT_BUSINESS_DAY",
        "explanation": "Ngân hàng/đối tác tại Việt Nam nghỉ, tiền thường về vào giờ mở cửa của ngày làm việc kế tiếp."
      },
      "freshness": { "status": "FRESH", "source": "SCRAPE", "captured_at": "2026-12-23T15:50:00Z" },
      "promo": null,
      "under_review": false,
      "cash_payin_info": "",
      "notice": "",
      "click_out_url": "/out/8e263239-c9b1-44a1-ab91-b213c78fc001?cid=bc659e72-5aea-4aa8-b129-77d17f0b4c10"
    }
  ],
  "disclaimer": "…"
}
```

**Đọc kết quả**

| Trường | Ý nghĩa |
|---|---|
| `mid_rate` | Tỷ giá thị trường dùng làm mốc. `stale: true` khi cũ hơn 36 giờ; `null` khi chưa có |
| `benchmark_receive` | Số VND theo tỷ giá thị trường, chưa trừ phí nào |
| `bank_reference` | Mốc "nếu đổi qua ngân hàng": `receive_amount` ở chế độ `SEND`, `pay_amount` ở chế độ `RECEIVE`. `null` nếu chưa có tỷ giá ngân hàng trong 72 giờ |
| `hidden_count` | Số kênh bị bộ lọc ẩn |
| `results[]` | Xếp theo `receive_amount` giảm dần (`SEND`) hoặc `pay_amount` tăng dần (`RECEIVE`). Kênh `eligible: false` luôn ở cuối, các số tiền bằng 0. Mỗi phần tử là một cách nộp/nhận, nên một hãng có thể xuất hiện nhiều lần; trang web gom lại thành một thẻ cho mỗi hãng |
| `delta_vs_best` | ≤ 0. `SEND`: số VND ít hơn kênh đứng đầu. `RECEIVE`: số ngoại tệ phải trả thêm, ghi dưới dạng số âm |
| `cost` | Bóc tách chi phí theo [SRS §3.2](03-SRS.md#32-chế-độ-send--người-dùng-nhập-số-tiền-bỏ-ra-a). `fx_markup_vnd` âm nghĩa là tỷ giá tốt hơn thị trường. `null` khi không hợp lệ hoặc tỷ giá mốc đã cũ |
| `ineligible_reason` | `BELOW_MIN`, `ABOVE_MAX`, `NO_FEE_TIER`, `NO_RATE`, `NOT_FEASIBLE` |
| `eta` | `latest` là mốc thận trọng (phân vị 90). `explanation_code`: `NORMAL`, `AFTER_CUTOFF`, `SOURCE_NON_BUSINESS_DAY`, `PAYOUT_NEXT_BUSINESS_DAY` |
| `freshness` | `STALE` khi giá cũ hơn 6 giờ (thu thập tự động) hoặc 72 giờ (nhập tay). Giá cũ hơn 7 ngày không xuất hiện trong kết quả |
| `promo` | Ưu đãi đã áp dụng: `promo_id`, `title`, `kind`, `first_transfer_only` |
| `notice` | Điều kiện của kênh, ví dụ Wise tuyến Trung Quốc; chuỗi rỗng nếu không có |

**Ví dụ chế độ `RECEIVE`:** muốn người nhà nhận 20.000.000đ từ Hàn Quốc, có áp dụng ưu đãi:
```json
{ "corridor": "KR-VN-KRW-VND", "mode": "RECEIVE", "amount": "20000000", "apply_promos": true }
```
Kết quả: E9pay đứng đầu với `pay_amount` 1.033.736 ₩ (phí 5.000 ₩ trừ vào tiền gửi, tỷ giá 19,441345); Cross thứ hai với 1.034.360 ₩ nhờ ưu đãi `FEE_WAIVER` "Miễn phí lần chuyển đầu tiên".

**Lỗi:** 404 (hành lang), 422 (số tiền, enum), 429, 503.

### 4.4 `GET /out/{product_id}`

Tham số `cid` (không bắt buộc) là `comparison_id`. Ghi một dòng `click_outs` rồi trả **302** tới website của nhà cung cấp; không kèm dữ liệu nào của người dùng (BR-20). Không có sản phẩm thì 404. Giao diện dùng đường dẫn ngắn `/out/{product_id}`.

### 4.5 `GET /rates/mid`

`GET /rates/mid?pair=JPY-VND`
```json
{ "pair": "JPY-VND", "rate": "160.984000", "source": "wise.com (tỷ giá thị trường)", "captured_at": "2026-12-23T15:57:51.718780Z", "stale": false }
```
Cặp tiền: `JPY-VND`, `KRW-VND`, `CNY-VND`. Cặp khác trả 404.

### 4.6 `GET /rates/mid/history`

`GET /rates/mid/history?pair=JPY-VND&range=7d`. `range`: `7d`, `30d` (mặc định), `90d`.
```json
{
  "pair": "JPY-VND",
  "range": "7d",
  "interval": "1d",
  "stats": { "min": "160.984000", "max": "161.745156", "avg": "161.3784", "current": "160.984000", "current_vs_avg_pct": "-0.24" },
  "points": [
    { "t": "2026-12-17", "rate": "161.471239" },
    { "t": "2026-12-18", "rate": "161.745156" },
    { "t": "2026-12-23", "rate": "160.984000" }
  ]
}
```
(`points` rút gọn.) Mỗi ngày một điểm là giá cuối ngày theo giờ Việt Nam; điểm hôm nay là giá mới nhất. Ngày không có dữ liệu bị bỏ qua. Chưa có dữ liệu thì `stats` là `null`.

### 4.7 `GET /rates/trend`

`GET /rates/trend?pair=JPY-VND&window=30d`. `window`: `30d` (mặc định), `90d`.
```json
{
  "pair": "JPY-VND",
  "window": "30d",
  "label": "VERY_POOR",
  "reason": null,
  "percentile": "0",
  "deviation_pct": "-0.60",
  "headline": "Tỷ giá đang thấp trong 29 ngày qua (−0,60% so với trung bình). Nếu chưa gấp, có thể cân nhắc chờ.",
  "disclaimer": "Dựa trên dữ liệu quá khứ, không phải dự báo. Tỷ giá có thể tiếp tục biến động."
}
```
- `percentile`: tỷ lệ số ngày có tỷ giá thấp hơn hôm nay, từ 0 đến 1.
- `label`: `VERY_GOOD`, `GOOD`, `NEUTRAL`, `POOR`, `VERY_POOR` (SRS §3.8).
- Có dữ liệu ít hơn 2/3 số ngày của cửa sổ thì `label: null`, `reason: "INSUFFICIENT_DATA"`.

### 4.8 `POST /tools/batch-vs-single`

```json
{ "corridor": "JP-VN-JPY-VND", "total_amount": "1200000", "frequencies": [12, 6, 4] }
```
`frequencies` là số lần gửi của từng phương án (1–12 giá trị, mỗi giá trị 1–365; mặc định `[12, 6, 4]`). Phương án đầu tiên là mốc để tính tiết kiệm.
```json
{
  "assumption": "Tỷ giá không đổi trong suốt kỳ",
  "options": [
    { "transfers": 12, "amount_each": "100000", "best_product_id": "8e263239-…", "receive_each_vnd": "15958320", "total_receive_vnd": "191499840",
      "cost_each_vnd": "140080.000000", "total_cost_vnd": "1680960.000000", "saving_vs_baseline_vnd": "0" },
    { "transfers": 6, "amount_each": "200000", "best_product_id": "8e263239-…", "receive_each_vnd": "32058320", "total_receive_vnd": "192349920",
      "cost_each_vnd": "138480.000000", "total_cost_vnd": "830880.000000", "saving_vs_baseline_vnd": "850080" },
    { "transfers": 4, "amount_each": "300000", "best_product_id": "8e263239-…", "receive_each_vnd": "48158320", "total_receive_vnd": "192633280",
      "cost_each_vnd": "136880.000000", "total_cost_vnd": "547520.000000", "saving_vs_baseline_vnd": "1133440" }
  ],
  "warnings": ["Gửi thưa hơn nghĩa là người nhà nhận tiền thưa hơn và bạn chịu rủi ro tỷ giá trong thời gian giữ tiền."]
}
```

### 4.9 `POST /tools/split-transfer`

```json
{ "corridor": "JP-VN-JPY-VND", "amount": "2000000", "max_parts": 3 }
```
`max_parts` từ 1 đến 3, mặc định 3.
```json
{
  "result": {
    "single_best": {
      "parts": [ { "product_id": "0ad5763b-…", "amount": "2000000", "receive": "318889341" } ],
      "total_receive": "318889341"
    },
    "plans": [
      {
        "parts": [
          { "product_id": "5a4ac720-…", "amount": "1000000", "receive": "160718250" },
          { "product_id": "5a4ac720-…", "amount": "1000000", "receive": "160718250" }
        ],
        "total_receive": "321436500"
      }
    ],
    "suggest_split": true,
    "gain_vs_single": "2547159",
    "step": "5000"
  },
  "computation_ms": 17,
  "warnings": [
    "Chuẩn bị giấy tờ chứng minh nguồn tiền cho từng giao dịch.",
    "Không chia nhỏ giao dịch nhằm né quy định báo cáo."
  ]
}
```
(`plans` rút gọn: phương án 3 phần cũng được trả về.) `plans` có tối đa một phương án cho mỗi số phần. `single_best` là `null` khi không kênh nào nhận cả khoản trong một lần. `suggest_split` theo BR-17. `step` là bước lưới của thuật toán ([SRS §3.7](03-SRS.md#37-tối-ưu-chia-luồng-f12)).

### 4.10 `POST /tools/salary-convert`

```json
{ "corridor": "JP-VN-JPY-VND", "base_hourly": "1200", "regular_hours": "160",
  "overtime": [ { "multiplier": "1.25", "hours": "20" } ], "bonus": "0" }
```
`overtime` và `bonus` không bắt buộc. Người gọi tự đưa hệ số.
```json
{
  "gross": "222000.00",
  "gross_vnd_mid": "35738448",
  "best_receive_vnd": "35600320",
  "best_product_id": "8e263239-c9b1-44a1-ab91-b213c78fc001",
  "note": "Số tiền trước thuế và bảo hiểm, chỉ mang tính tham khảo."
}
```

### 4.11 `POST /webhooks/telegram`

Telegram gọi endpoint này khi người dùng nhắn bot. Header `X-Telegram-Bot-Api-Secret-Token` phải khớp biến môi trường `TELEGRAM_WEBHOOK_SECRET`; sai hoặc chưa cấu hình thì 401. Xử lý xong luôn trả 200.

Lệnh bot hiểu: `/start <mã liên kết>` (kết nối tài khoản), `TẮT` hoặc `STOP` (tạm dừng mọi cảnh báo), `TỶ GIÁ` (xem tỷ giá hiện tại). Không cấu hình webhook thì ứng dụng tự nhận tin bằng long polling. Trên web thật, bot **chưa được cấu hình**.

---

## 5. Trang HTML

Trang được render ở máy chủ, gọi cùng lớp service với API JSON nên số liệu giống nhau. 🔐: cần đăng nhập. 🛡️: cần vai trò `DATA_OPS` hoặc `ADMIN`.

### 5.1 Công khai

| Đường dẫn | Mô tả |
|---|---|
| `GET /` | Trang chủ kèm bộ lọc và kết quả |
| `GET /so-sanh?corridor=&mode=&amount=&pay_in=&payout=&speed=&promos=on` | So sánh theo tham số trên URL. Với htmx (header `HX-Request`) chỉ trả phần danh sách kết quả |
| `GET /c/{comparison_id}` | Mở lại một lượt so sánh: chuyển hướng về `/so-sanh` với tham số cũ và tính bằng dữ liệu mới nhất |
| `GET /c/{id}/phieu` · `GET /c/{id}/card.png?product=&label=` | Phiếu gửi người nhà và ảnh PNG 1080×1350 |
| `GET /nha-cung-cap/{slug}` | Hồ sơ, giấy phép, sản phẩm, hạn mức |
| `GET /bieu-do/{pair}` | Biểu đồ và nhãn xu hướng |
| `GET /cong-cu` · `/cong-cu/gop-don` · `/cong-cu/chia-luong` · `/cong-cu/quy-doi-luong` | Công cụ tính |
| `GET /uu-dai` · `POST /uu-dai/{id}/phan-hoi` | Ưu đãi và phản hồi mã dùng được hay không |
| `GET /kiem-tra?q=` | Đối chiếu tên, link, số tài khoản với danh sách cấp phép |
| `GET /huong-dan` · `/huong-dan/{slug}` | Bài hướng dẫn |
| `GET`/`POST /bao-sai-gia` | Báo sai giá |
| `GET /phuong-phap` | Cách tính và nguồn dữ liệu |
| `GET /r/{token}` · `POST /r/{token}/da-nhan` | Trang cho người nhận và nút "Đã nhận được tiền" (tắt cùng phần tài khoản, xem 5.2) |
| `GET /out/{product_id}?cid=` | Click-out |

### 5.2 Tài khoản

Tắt mặc định từ `v0.6.0`: các đường dẫn `/tai-khoan/*` và `/r/*` trả 404, `/dang-nhap` chỉ mở khi đi từ `/admin`. Bật lại bằng `ACCOUNTS_ENABLED=true`.

| Đường dẫn | Mô tả |
|---|---|
| `GET /dang-nhap` · `POST /dang-nhap/otp` · `POST /dang-nhap/xac-minh` | Đăng nhập OTP |
| `GET /dang-nhap/google` · `/dang-nhap/google/callback` | Đăng nhập Google |
| `POST /dang-xuat` 🔐 | Đăng xuất |
| `GET`/`POST /tai-khoan` 🔐 | Tổng quan; sửa tên hiển thị và múi giờ |
| `/tai-khoan/canh-bao` · `/tai-khoan/canh-bao/{id}` 🔐 | Tạo, tạm dừng, bật lại, xóa cảnh báo (tối đa 10 cái đang bật) |
| `/tai-khoan/nhac-nho` · `/tai-khoan/nhac-nho/{id}` 🔐 | Nhắc gửi; đánh dấu "Đã gửi tháng này" |
| `/tai-khoan/nguoi-nhan` · `/tai-khoan/nguoi-nhan/{id}/thu-hoi` 🔐 | Tạo và thu hồi link cho người nhận |
| `POST /tai-khoan/telegram` · `/tai-khoan/telegram/ngat` 🔐 | Kết nối và ngắt Telegram |
| `/tai-khoan/xuat-du-lieu` 🔐 | Tải dữ liệu cá nhân (JSON) |
| `POST /tai-khoan/xoa` 🔐 | Xóa tài khoản ngay, phải gõ lại email |

### 5.3 Quản trị 🛡️

| Đường dẫn (sau `/admin`) | Mô tả |
|---|---|
| `/` | Tổng quan, tỷ giá chờ duyệt, độ tươi dữ liệu |
| `/providers`, `/providers/{id}`, `/providers/{id}/licenses`, `/licenses/{id}` | Nhà cung cấp và giấy phép |
| `/products/new`, `/products`, `/products/{id}`, `/products/{id}/fees`, `/products/{id}/rates` | Sản phẩm, biểu phí, tỷ giá nhập tay |
| `/rates/{id}/approve`, `/rates/{id}/reject` | Duyệt tỷ giá lệch > 5%; người nhập không tự duyệt được (BR-19) |
| `/promos`, `/holidays`, `/guides`, `/licensed` | Ưu đãi, ngày lễ, hướng dẫn, danh sách tổ chức được cấp phép |
| `/reports` | Báo sai giá |
| `/users`, `/audit` | Phân quyền, nhật ký |
| `/demo` | Chạy kịch bản demo, chỉ khi `DEMO_MODE=true` |

---

## 6. Phần dự kiến (chưa có)

[openapi.yaml](openapi.yaml) vẫn giữ đặc tả của các endpoint dưới đây để tham khảo cho chương "Hướng phát triển". Trường `x-status` cho biết tình trạng:

| `x-status` | Nghĩa | Gồm |
|---|---|---|
| `implemented` | Đang chạy | 12 endpoint ở §3 |
| `html-only` | Đã có trang HTML (ghi ở `x-html-route`), **chưa có JSON** | Mở lại so sánh, báo sai giá, phiếu, ưu đãi, hướng dẫn, kiểm tra kênh, đăng nhập, hồ sơ, kênh thông báo, cảnh báo, nhắc nhở, link người nhận, biểu phí và tỷ giá trong quản trị |
| `planned` | Chưa có ở dạng nào | Lịch sử "kênh tốt nhất", gợi ý ngày gửi dạng JSON, và toàn bộ phần HPT: đánh giá, hỏi đáp, kiểm tra hồ sơ, báo cáo kênh đáng ngờ, nhật ký gửi tiền và thuế, webhook LINE/Zalo/Messenger, cổng đối tác, kiểm duyệt |

Nếu làm API JSON cho phần cần đăng nhập thì dùng lại cookie phiên và thêm header CSRF; phân trang bằng con trỏ (`cursor`, `limit`).

---

## 7. Kiểm tra tài liệu khớp với hệ thống

`openapi.yaml` viết tay nên phải tự giữ cho khớp:
1. Đổi `crates/app/src/api.rs` hoặc `dto.rs` thì sửa `openapi.yaml` và tài liệu này trong cùng commit.
2. Trước mỗi lần phát hành, gọi thử 12 endpoint trên web thật và so tên trường, kiểu dữ liệu với schema.

Lần kiểm tra gần nhất: 23/12/2026, bản `v0.5.0`. Bước này chưa có trong CI.
