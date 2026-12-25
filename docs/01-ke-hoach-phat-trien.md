# WISCHECK — KẾ HOẠCH THỰC HIỆN ĐỒ ÁN HẾT MÔN

| Thuộc tính | Giá trị |
|---|---|
| Tên đề tài | **Wischeck — Web app so sánh chi phí chuyển tiền kiều hối cho người lao động Việt Nam ở nước ngoài** |
| Loại | Đồ án hết môn (sản phẩm phần mềm) |
| Nhóm thực hiện | 2–3 sinh viên *(giả định; §7 có phương án cho 1 sinh viên)* |
| Thời gian | 16 tuần (1 học kỳ) |
| Ngân sách | **≈ 0 đồng** (công cụ miễn phí, credit sinh viên) |
| Công nghệ | Rust (axum, sqlx, tokio, Askama + htmx), PostgreSQL |
| Bản đang chạy | https://wischeck.tech, phiên bản `v0.6.0` (25/12/2026). Tình trạng từng hạng mục: [§8.1](#81-tình-trạng-thực-hiện-23122026) |
| Tài liệu liên quan | [02-URD.md](02-URD.md) · [03-SRS.md](03-SRS.md) · [04-API.md](04-API.md) · [openapi.yaml](openapi.yaml) · [06-ke-hoach-trien-khai.md](06-ke-hoach-trien-khai.md) |
| Quy ước | **[CẦN XÁC NHẬN]**: giả định cần kiểm chứng hoặc cần giảng viên hướng dẫn (GVHD) đồng ý |

---

## 1. Đặt vấn đề

Người lao động Việt Nam ở Nhật, Hàn, Trung Quốc, Đài Loan gửi tiền về nhà hằng tháng nhưng thường chọn kênh theo "phí ghi trên app". Phần lớn chi phí thật lại nằm ở **chênh lệch tỷ giá so với tỷ giá thị trường (FX markup)**, thứ người gửi không nhìn thấy. Ví dụ: app ghi "miễn phí" nhưng áp tỷ giá thấp hơn thị trường 1,5%, nên với 100.000 JPY người gửi thực tế mất khoảng 258.000đ.

**Wischeck** là web app giúp người gửi:
1. Xếp hạng các kênh chuyển tiền theo **số VND người nhà thực nhận**.
2. Thấy **phí ẩn bằng con số cụ thể**.
3. Theo dõi tỷ giá, nhận cảnh báo qua Telegram/Email, và dùng các công cụ tối ưu (gộp đơn, chia luồng, quy đổi lương).

Wischeck **không giữ tiền và không thực hiện giao dịch**; nó chỉ cung cấp thông tin.

## 2. Mục tiêu đồ án

### 2.1 Mục tiêu sản phẩm
Xây dựng web app chạy thật trên Internet. Hành lang chính là **JPY→VND**; hai hành lang **KRW→VND** và **CNY→VND** được thêm ở mức P3. Thêm hành lang mới chỉ cần thêm dữ liệu và bộ đọc nguồn, không sửa công thức.

### 2.2 Mục tiêu học thuật (điểm nhấn khi bảo vệ)
| # | Nội dung | Thể hiện ở |
|---|---|---|
| H1 | Mô hình hóa chi phí chuyển tiền: tách phí niêm yết và phí ẩn tỷ giá, chuẩn hóa so sánh trên cùng số tiền bỏ ra | SRS §3.2–3.3 |
| H2 | Tính toán tiền tệ chính xác bằng `Decimal`, kiểm chứng bằng golden test và property-based test | SRS §3.4, §12 |
| H3 | Bài toán tối ưu **chia luồng** khoản tiền lớn bằng quy hoạch động, so sánh với vét cạn | SRS §3.7 |
| H4 | Tính thời gian tiền về (ETA) theo giờ chốt, múi giờ, ngày lễ 2 nước | SRS §3.10 |
| H5 | Hệ thống cảnh báo hướng sự kiện, có hysteresis chống gửi lặp | SRS §3.8, BR-12 |
| H6 | Ứng dụng Rust cho web backend: an toàn kiểu, hiệu năng, kiến trúc phân lớp | Kế hoạch §6, SRS §10 |

### 2.3 Tiêu chí thành công (đo được khi bảo vệ)
| Tiêu chí | Mục tiêu |
|---|---|
| Chức năng | 100% tính năng mức P1 và P2 hoạt động trên bản triển khai thật |
| Đúng đắn | 100% golden test và property test xanh; độ phủ test ≥ 80% cho `quote-engine`, `eta`, `insights` |
| Độ chính xác | Sai lệch "thực nhận" so với máy tính phí công khai của nhà cung cấp ≤ 0,5% trên ≥ 20 mẫu |
| Hiệu năng | API so sánh p95 ≤ 200 ms ở 50 request/giây trên máy 1 vCPU |
| Tối ưu chia luồng | Cho kết quả trùng với vét cạn trên 100% bộ test nhỏ; chạy < 100 ms với số tiền lớn |
| Khả dụng | Thử nghiệm với 5–10 người dùng thật (người quen đang làm việc ở nước ngoài); điểm SUS ≥ 70 |

## 3. Nguyên tắc sản phẩm

1. **Trung lập:** thứ hạng chỉ phụ thuộc số tiền thực nhận và bộ lọc người dùng chọn.
2. **Chỉ niêm yết kênh có giấy phép:** dựa trên danh sách công khai của cơ quan quản lý (ví dụ FSA Nhật Bản).
3. **Không giữ tiền, không thực hiện giao dịch.**
4. **Minh bạch dữ liệu:** mỗi con số có nguồn và thời điểm cập nhật.
5. **Không khuyến nghị đầu tư:** nhãn xu hướng chỉ mô tả quá khứ.
6. **Dữ liệu cá nhân tối thiểu:** chức năng so sánh dùng được mà không cần đăng nhập.
7. **Chỉ web, không bắt cài đặt:** mở tốt trong trình duyệt của Zalo/LINE/Messenger.
8. **Trung thực học thuật:** giao diện ghi rõ *"Dự án học thuật — số liệu mang tính tham khảo"*.

## 4. Phạm vi

### 4.1 Hình thái sản phẩm
| Trong phạm vi | Ngoài phạm vi |
|---|---|
| 1 web app responsive (mobile-first), gồm trang người dùng và trang quản trị | App native, PWA cài đặt, Web Push, chế độ offline |
| API JSON `/api/v1` (dùng cho biểu đồ, kiểm thử tự động; được tài liệu hóa bằng OpenAPI) | API công khai cho bên thứ ba, cổng đối tác |
| Thông báo qua **Telegram Bot** và **Email** | Zalo OA/ZNS, LINE OA, Messenger (tốn phí hoặc cần doanh nghiệp/duyệt app) |
| Dữ liệu thật thu thập tự động mỗi giờ từ nguồn công khai + nhập tay trong `/admin` | Hợp đồng dữ liệu, affiliate, giao dịch thật |

### 4.2 Danh mục tính năng theo mức ưu tiên

| Mức | Ý nghĩa | Thời gian |
|---|---|---|
| **P1 — Lõi** | Bắt buộc; đủ để bảo vệ giữa kỳ | Tuần 1–8 |
| **P2 — Mở rộng** | Bắt buộc; tạo điểm nhấn học thuật | Tuần 9–12 |
| **P3 — Tùy chọn** | Làm nếu còn thời gian, theo thứ tự ưu tiên | Tuần 13–14 |
| **HPT — Hướng phát triển** | Không làm trong đồ án; đặc tả được giữ lại trong URD/SRS để trình bày ở chương "Hướng phát triển" | — |

| Mã | Tính năng | Mức | Ghi chú |
|---|---|---|---|
| F01 | Bộ tính "Thực nhận" & bóc tách phí ẩn | **P1** | Trọng tâm (H1, H2) |
| F02 | Bộ lọc nộp/nhận/tốc độ & ETA | **P1** | H4 |
| F03 | Biểu đồ tỷ giá 7/30/90 ngày | **P1** | |
| F10 | Nhãn giấy phép & hồ sơ nhà cung cấp (có mục "Cách nộp tiền mặt") | **P1** | |
| ADM | Trang quản trị: nhà cung cấp, sản phẩm, biểu phí, giấy phép, tỷ giá | **P1** | |
| AUTH | Đăng nhập Google + OTP email | **P2** | |
| NTF | Thông báo Telegram + Email | **P2** | |
| F04 | Nhãn "Gửi ngay hay chờ thêm" | **P2** | |
| F05 | Cảnh báo tỷ giá | **P2** | H5 |
| F11 | Gộp đơn và gửi lẻ | **P2** | |
| F12 | Tối ưu chia luồng | **P2** | H3, điểm nhấn thuật toán |
| F13 | Phiếu so sánh gửi người nhà (ảnh PNG) | **P2** | |
| F20 | Quy đổi lương & tăng ca | **P2** | |
| F06 | Ưu đãi (nhập tay và tự đọc từ trang của hãng) | P3 | |
| F07 | Nhắc gửi định kỳ & so với hôm qua | P3 | |
| F14 | Link theo dõi cho người nhận | P3 | |
| F18 | Kiểm tra giấy phép/lừa đảo (bản đơn giản: đối chiếu danh sách cấp phép) | P3 | |
| F09 | Hướng dẫn eKYC (2–3 bài mẫu) | P3 | |
| — | Thêm hành lang KRW→VND, CNY→VND | P3 | Đã có. TWD→VND chuyển sang HPT |
| F08 | Đánh giá có xác minh (OCR, kiểm duyệt) | HPT | Cần cộng đồng và đội kiểm duyệt |
| F15 | Nhật ký gửi tiền & hồ sơ thuế | HPT | Cần chuyên gia thuế duyệt nội dung |
| F16 | Máy kiểm tra hồ sơ gửi tiền | HPT | Cần dữ liệu quy định chính xác |
| F21 | Hỏi đáp cộng đồng | HPT | Cần kiểm duyệt nội dung |
| — | Cổng đối tác, kênh Zalo/LINE/Messenger, đăng nhập Facebook/Zalo/LINE/Apple | HPT | |

### 4.3 Tính năng đã loại vì không phù hợp với web
| Mã | Tính năng | Lý do |
|---|---|---|
| F17 | Sổ thu chi 2 đồng tiền | Cần ghi chép nhanh hằng ngày, cần hoạt động offline, nên hợp với app native hơn |
| F19 | Bản đồ điểm nạp/rút tiền mặt quanh đây | Phụ thuộc định vị liên tục; thay bằng mục "Cách nộp tiền mặt" dạng văn bản trong F10 |
| — | Web Push | Trên iPhone phải cài web vào màn hình chính mới dùng được |

## 5. Chiến lược dữ liệu (chi phí 0 đồng)

Từ `v0.2.1`, bản công khai chỉ dùng **dữ liệu thật**, lấy tự động từ nguồn miễn phí. Danh sách nguồn, đường dẫn và hãng đã loại nằm ở [README](../README.md#nguồn-dữ-liệu).

| Dữ liệu | Cách lấy | Tần suất | Ghi chú |
|---|---|---|---|
| Tỷ giá thị trường (mid-market) | Wise Comparison API cho JPY, CNY; open.er-api.com cho cả 3 đồng tiền; dự phòng fawazahmed0/currency-api | Mỗi 60 phút | open.er-api và currency-api chỉ cập nhật theo ngày, nên biểu đồ theo ngày |
| Lịch sử 90 ngày | Nạp ngược (backfill) từ currency-api | 1 lần khi khởi tạo; tự nạp lại khi cặp tiền thiếu dữ liệu | Để biểu đồ và nhãn xu hướng có dữ liệu ngay |
| Mốc "đổi qua ngân hàng" | Bảng tỷ giá XML công khai của Vietcombank | Mỗi 60 phút | Chỉ để đối chiếu, không dùng làm tỷ giá thị trường |
| Phí và tỷ giá của các hãng | Đọc chữ trong HTML hoặc JSON công khai: Wise, DCOM, Brastel (Nhật), E9pay, Cross (Hàn), Wise (Trung Quốc) | Mỗi 60 phút | Chỉ hãng đã kiểm tra điều khoản và `robots.txt`. Hãng cấm hoặc chặn thì không lấy |
| Phí và tỷ giá nhập tay | Trang quản trị | Khi cần | Dùng để sửa nhanh khi nguồn tự động lỗi |
| Ưu đãi | Đọc từ trang của hãng (hiện có Cross) hoặc nhập tay | Mỗi 60 phút | Ưu đãi biến mất khỏi trang thì tự ngừng |
| Giấy phép | Nhập từ danh sách công khai của cơ quan quản lý, kèm số đăng ký và link tra cứu | 1 lần + cập nhật khi cần | Rà lại trước khi bảo vệ |
| Ngày lễ | Lịch nghỉ ngân hàng Nhật và Việt Nam đến hết 2027; nhập thêm bằng CSV trong `/admin` | Hằng năm | **Chưa có lịch lễ Hàn Quốc, Trung Quốc và Tết Nguyên đán**, nên ETA chưa tính các ngày này |
| **Chế độ demo** | `DEMO_MODE=true`: 4 nhà cung cấp mẫu Demo A–D và kịch bản biến động tỷ giá | Khi trình diễn | Không bật trên bản công khai |

> **Tên và logo nhà cung cấp:** bản công khai đang dùng tên và logo thật, kèm nguồn, giờ cập nhật và dòng "Dự án học thuật". Cần GVHD đồng ý; nếu không thì ẩn danh [CẦN XÁC NHẬN với GVHD].

## 6. Kiến trúc kỹ thuật (đơn giản hóa cho đồ án)

**Nguyên tắc:** một binary Rust, một CSDL PostgreSQL. Không Redis, không message broker, không microservice.

```mermaid
flowchart LR
  U[Trình duyệt<br/>HTML + htmx + SVG] -- HTTPS --> CF[Cloudflare Tunnel]
  CF --> APP
  TG[Telegram] <--> APP
  subgraph APP["wischeck (1 binary, axum + tokio)"]
    WEB[Trang HTML<br/>Askama + htmx]
    API[JSON API /api/v1]
    SVC[Lớp service]
    CORE[[quote-engine · eta · insights<br/>thuần Rust, không IO]]
    JOBS[Job định kỳ<br/>tokio interval]
    NOTI[Telegram · Email]
  end
  WEB --> SVC
  API --> SVC
  SVC --> CORE
  SVC --> PG[(PostgreSQL)]
  JOBS --> SVC
  JOBS --> NOTI
  JOBS -- mỗi giờ --> FX[Nguồn tỷ giá và<br/>trang công khai của hãng]
```

### 6.1 Lựa chọn công nghệ

| Thành phần | Lựa chọn | Lý do chọn cho đồ án |
|---|---|---|
| Web framework | `axum` + `tower-http` | Phổ biến, tài liệu tốt |
| Giao diện | **Askama** (template HTML) + **htmx**; CSS viết tay theo [quy chuẩn thiết kế](05-quy-chuan-thiet-ke-frontend.md) | Ít rủi ro hơn Leptos/WASM; nhẹ cho điện thoại yếu; không có bước build CSS/JS |
| Biểu đồ | SVG tự vẽ trong `static/js/chart.js` | Chỉ có một biểu đồ đường, không cần thư viện |
| CSDL | PostgreSQL ≥ 14 + `sqlx` (truy vấn viết tay, có tham số; migration nằm trong binary) | Không cần TimescaleDB: chuỗi tỷ giá nhỏ, dùng index + materialized view là đủ |
| Tiền tệ | `rust_decimal` | Cấm `f64` cho tiền |
| Thời gian | `chrono` + `chrono-tz` | |
| Cache | Bộ nhớ đệm tự viết trong tiến trình (`cache.rs`), giữ 60 giây | Thay cho Redis |
| Job định kỳ | `tokio::time::interval` + outbox trong bảng `notifications` | Thay cho apalis/Redis |
| Phiên đăng nhập | Bảng `sessions` trong Postgres (chỉ lưu mã băm của token); OAuth Google tự cài theo PKCE; OTP email | Cookie phiên đơn giản và an toàn hơn JWT cho web cùng origin |
| Rate limit | Middleware tự viết (`ratelimit.rs`), cửa sổ 1 phút | |
| Thu thập dữ liệu | `reqwest` + bộ đọc HTML/JSON riêng cho từng hãng (`scrape.rs`) | |
| Email | `lettre` qua SMTP của dịch vụ có gói miễn phí | |
| Telegram | Bot API qua `reqwest` | Miễn phí |
| Ảnh phiếu | Dựng SVG → `resvg` → PNG, render khi được yêu cầu, cache trên đĩa | Không cần S3 |
| OpenAPI | [openapi.yaml](openapi.yaml) viết tay | Ít endpoint, không cần sinh tự động |
| Kiểm thử | `cargo test`, `proptest`, `#[sqlx::test]` với PostgreSQL thật | |

### 6.2 Cấu trúc Cargo workspace
```
wischeck/
├── Cargo.toml
├── crates/
│   ├── domain/         # Currency, Product, FeeTier, RateTier… (thuần)
│   ├── quote-engine/   # F01, F11, F12, F20 (thuần) — trọng tâm kiểm thử
│   ├── eta/            # ETA theo giờ chốt, ngày lễ (thuần)
│   ├── insights/       # Nhãn xu hướng F04, so với hôm qua F07 (thuần)
│   └── app/            # binary `wischeck`: axum (HTML + /api/v1), sqlx, thu thập, job, telegram, email, ảnh phiếu
├── migrations/         # nhúng vào binary, tự chạy khi khởi động
├── templates/          # Askama
├── static/             # CSS, htmx, chart.js, logo
├── assets/fonts/       # font vẽ ảnh phiếu
├── deploy/             # script dựng máy, cài, sao lưu
├── .github/workflows/  # CI và Release
└── docs/
```

### 6.3 Hạ tầng
| Nhu cầu | Đang dùng |
|---|---|
| Máy chủ | VM Ubuntu 24.04, 2 vCPU / 1 GiB, credit Azure for Students (hết hạn 08/06/2027) |
| PostgreSQL | PostgreSQL 16 trên cùng VM |
| Tên miền, HTTPS | `wischeck.tech` (miễn phí năm đầu qua GitHub Student Pack), HTTPS qua Cloudflare Tunnel |
| CI/CD | GitHub Actions: `fmt`, `clippy`, test; gắn tag thì build gói cài đặt. Lên máy chủ bằng `install.sh` |
| Theo dõi lỗi | Log `tracing` qua `journalctl` |
| Email, Telegram | Chưa cấu hình |
| Chạy cục bộ | `docker compose up` (app + Postgres) để demo dự phòng khi mất mạng; chưa build thử |

Chi tiết và việc còn lại: [06-ke-hoach-trien-khai.md](06-ke-hoach-trien-khai.md).

## 7. Phân công nhóm

| Thành viên | Vai trò chính | Phụ trách |
|---|---|---|
| SV1 | Backend & thuật toán | `domain`, `quote-engine` (F01, F11, F12, F20), `eta`, `insights`, CSDL, kiểm thử lõi, benchmark |
| SV2 | Web & tích hợp | Trang Askama/htmx, biểu đồ, trang quản trị, đăng nhập, Telegram/Email, cảnh báo, ảnh phiếu, triển khai |
| SV3 *(nếu có)* | Dữ liệu, kiểm thử & báo cáo | Thu thập và nhập dữ liệu, adapter tự động/mô phỏng, đo độ chính xác, thử nghiệm người dùng (SUS), tổng hợp báo cáo |

- **Nhóm 2 người:** SV1 và SV2 chia phần việc của SV3; bỏ các mục P3.
- **Làm 1 mình:** giữ P1 + F04, F05 (chỉ Telegram), F12; các mục còn lại chuyển sang HPT.

Cả nhóm cùng viết báo cáo; mỗi người viết phần mình làm.

## 8. Kế hoạch 16 tuần

| Tuần | Công việc | Sản phẩm bàn giao | Mốc |
|---|---|---|---|
| 1 | Khảo sát người dùng (phỏng vấn 5–10 người qua mạng), chốt phạm vi với GVHD; học Rust/axum/sqlx | Biên bản khảo sát, URD v1 | Duyệt đề cương |
| 2 | Thiết kế CSDL, dựng workspace, CI, Docker; khảo sát nguồn dữ liệu nhà cung cấp | ERD, repo chạy được | |
| 3–4 | `domain` + `quote-engine` (SEND/RECEIVE, phí bậc, ưu đãi) + golden/property test; `eta` | Engine đạt 100% golden test | |
| 5–6 | Trang quản trị (CRUD nhà cung cấp, sản phẩm, biểu phí, giấy phép, tỷ giá); job kéo tỷ giá + backfill | Quản trị dùng được, có dữ liệu thật | |
| 7–8 | Trang so sánh, bộ lọc, chi tiết phí, hồ sơ nhà cung cấp, biểu đồ; triển khai lên Internet | **Bản P1 chạy thật** | **Báo cáo giữa kỳ** |
| 9–10 | Đăng nhập, Telegram + Email, cảnh báo (hysteresis, khung giờ im lặng), nhãn xu hướng, chế độ demo | Cảnh báo end-to-end | |
| 11–12 | F12 chia luồng (DP + vét cạn đối chứng + benchmark), F11, F20, F13 ảnh phiếu | **Bản P2 hoàn chỉnh** | Báo cáo tiến độ |
| 13–14 | Mục P3 theo thứ tự: F14 → F06 → F07 → F18 → F09 → KRW/CNY | Tính năng tùy chọn | Đóng băng tính năng cuối tuần 14 |
| 15 | Đo độ chính xác (≥ 20 mẫu), kiểm thử tải, thử nghiệm người dùng (SUS), sửa lỗi | Bảng kết quả đánh giá | |
| 16 | Hoàn thiện báo cáo, slide, video demo dự phòng, tập bảo vệ | Báo cáo + slide + video | **Nộp & bảo vệ** |

Báo cáo được viết song song từ tuần 1; mỗi 2 tuần gửi GVHD một bản cập nhật.

### 8.1 Tình trạng thực hiện (23/12/2026)

| Hạng mục | Tình trạng |
|---|---|
| P1: F01, F02, F03, F10, ADM | Xong phần chính, chạy trên web thật. Còn một số tiêu chí nhỏ: [URD §3.1](02-URD.md#31-tình-trạng-và-tiêu-chí-chưa-đạt) |
| P2: F04, F11, F12, F13, F20 | Xong, chạy trên web thật |
| P2: AUTH, NTF, F05 | Đã viết và có test, đã tắt trên web từ `v0.6.0` (`ACCOUNTS_ENABLED=false`). Chỉ còn đăng nhập quản trị qua `/admin` |
| P3: F06, F18, F09, tuyến Hàn và Trung Quốc | Xong mức cơ bản. F09 mới có 2 bài, chưa có ảnh minh họa |
| P3: F07, F14 | Đã viết và có test; tắt cùng mục AUTH |
| Đánh giá (§11): độ chính xác, tải, độ phủ test, SUS | **Chưa làm** |
| Báo cáo, slide, video | **Chưa làm** |

## 9. Chi phí

| Khoản | Chi phí |
|---|---|
| Máy chủ, CSDL, CI, email, Telegram | 0đ (free tier/credit sinh viên) |
| Tên miền riêng (tùy chọn) | 0–300.000đ/năm |
| Đo độ chính xác | 0đ: so với máy tính phí công khai, không giao dịch thật |
| **Tổng** | **≈ 0–300.000đ** |

## 10. Rủi ro & cách xử lý

| # | Rủi ro | Khả năng | Ảnh hưởng | Cách xử lý |
|---|---|---|---|---|
| R1 | Rust khó, nhóm học chậm (borrow checker, async) | Cao | Cao | Tuần 1 học theo "The Rust Book" + ví dụ axum; tránh lifetime phức tạp (clone khi cần); bắt đầu bằng crate thuần trước khi đụng async; dùng Askama + htmx thay vì Leptos |
| R2 | Nguồn dữ liệu của hãng thay đổi, bị chặn hoặc đổi điều khoản | Cao | Trung bình | Mỗi hãng một bộ đọc riêng, lỗi của hãng này không ảnh hưởng hãng khác; giá cũ có nhãn cảnh báo và bị loại sau 7 ngày; sửa tay được trong `/admin`; không cố vượt chặn |
| R3 | Máy chủ hoặc mạng gặp sự cố đúng hôm bảo vệ | Trung bình | Cao | Chạy `docker compose` cục bộ làm dự phòng; video demo quay sẵn; chế độ demo không phụ thuộc mạng ngoài |
| R4 | Phạm vi phình to | Cao | Cao | Mức P1/P2/P3/HPT rõ ràng; đóng băng tính năng cuối tuần 14 |
| R5 | Nguồn tỷ giá miễn phí chỉ cập nhật theo ngày | Cao | Thấp | Biểu đồ theo ngày; cảnh báo dựa trên lần cập nhật gần nhất; chế độ demo để trình diễn |
| R6 | Thành viên bận/không đều | Trung bình | Cao | Họp 2 lần/tuần, bảng Kanban (GitHub Projects), chia việc theo crate để ít xung đột |
| R7 | Hiểu sai dữ liệu phí của nhà cung cấp | Trung bình | Trung bình | Giữ link nguồn cho từng hãng, đối chiếu chéo 2 người, đo độ chính xác ở tuần 15 |

## 11. Phương pháp đánh giá (dùng cho chương "Thử nghiệm & đánh giá")

Cột "Tình trạng" ghi tại `v0.6.0`.

| Khía cạnh | Phương pháp | Công cụ | Tình trạng |
|---|---|---|---|
| Đúng đắn công thức | Golden test (bảng ví dụ SRS §3.4); property test các bất biến (tổng chi phí = phí + phí ẩn; số tiền tăng thì thực nhận không giảm trong cùng bậc phí) | `cargo test`, `proptest` | Có, chạy trong CI |
| Tối ưu chia luồng | So DP với vét cạn trên bộ test nhỏ (phải trùng); đo thời gian theo số nhà cung cấp và số tiền | `proptest`, `criterion` | Đối chiếu với vét cạn đã có trong CI; chưa đo benchmark. Một lần gọi thật với 2.000.000 JPY mất 17 ms |
| Độ chính xác dữ liệu | ≥ 20 mẫu: nhập cùng số tiền vào máy tính phí của nhà cung cấp và Wischeck, rồi tính sai lệch % | Bảng tính | Chưa đo |
| Hiệu năng | Kiểm thử tải API so sánh: p50/p95/p99 ở 10/50/100 request/giây | `oha` | Chưa đo |
| Khả dụng | 5–10 người dùng thực hiện 5 nhiệm vụ (so sánh, lọc, xem phí ẩn, đặt cảnh báo, tạo phiếu); đo tỷ lệ hoàn thành, thời gian và điểm SUS | Google Forms | Chưa làm |
| Chất lượng mã | `clippy -D warnings`, độ phủ test | `cargo llvm-cov` | `clippy` có trong CI; chưa đo độ phủ |

## 12. Sản phẩm nộp & cấu trúc báo cáo

**Sản phẩm nộp:** mã nguồn (GitHub), bản triển khai trực tuyến, URD, SRS, tài liệu API + `openapi.yaml`, báo cáo đồ án, slide, video demo.

**Cấu trúc báo cáo đề xuất** [CẦN XÁC NHẬN theo mẫu của khoa]:
1. **Tổng quan:** bối cảnh kiều hối, vấn đề phí ẩn, khảo sát các giải pháp hiện có, mục tiêu và phạm vi.
2. **Cơ sở lý thuyết & công nghệ:** tỷ giá mid-market và FX markup; mô hình phí; quy hoạch động; Rust (ownership, async/tokio), axum, sqlx, htmx.
3. **Phân tích & thiết kế:** URD (use case), SRS (yêu cầu, quy tắc nghiệp vụ), kiến trúc, CSDL (ERD), thiết kế API, thuật toán.
4. **Cài đặt:** cấu trúc mã nguồn, các module chính, giao diện, triển khai.
5. **Thử nghiệm & đánh giá:** kết quả theo §11.
6. **Kết luận & hướng phát triển:** các mục HPT (đánh giá cộng đồng, nhật ký thuế, Zalo/LINE, cổng đối tác, mô hình affiliate).

**Kịch bản demo khi bảo vệ (khoảng 7 phút)**, chạy trên web thật:
1. Nhập 100.000 JPY, xem xếp hạng. Chỉ ra phần "Mất ~…đ" gồm phí niêm yết và phí ẩn, rồi so với mốc đổi qua ngân hàng.
2. Lọc "Tiền mặt tại ATM" và "Tiền mặt tại quầy" (DCOM); chỉ ra các ô bị khóa vì chưa hãng nào công bố giá; xem ETA khi rơi vào cuối tuần.
3. Đổi sang chế độ "Nhà tôi nhận" với 20.000.000đ ở tuyến Hàn Quốc, bật ưu đãi người mới để thấy thứ hạng đổi.
4. Xem biểu đồ 30 ngày và nhãn "Gửi ngay hay chờ".
5. Đặt cảnh báo và nhận tin Telegram trên điện thoại *(chỉ khi bật `ACCOUNTS_ENABLED=true` và đã cấu hình bot; mặc định bỏ qua bước này)*.
6. Chia luồng 2.000.000 JPY: so phương án quy hoạch động với gửi 1 kênh.
7. Tạo phiếu gửi người nhà và chia sẻ qua Zalo.

Nếu mất mạng: dùng bản Docker với `DEMO_MODE=true`. Bản này có Demo A–D (gồm nộp ở cửa hàng tiện lợi, nhận qua MoMo, app "phí 0đ" có phí ẩn) và nút "Chạy kịch bản demo" đẩy tỷ giá vượt ngưỡng cảnh báo.

## 13. Lưu ý đạo đức & pháp lý (mức đồ án)
- Không thực hiện hay khuyến khích giao dịch thật; mọi kết quả có dòng miễn trừ "tham khảo".
- Thu thập dữ liệu chỉ từ trang công khai đã kiểm tra điều khoản sử dụng và `robots.txt`; tối đa 1 lần/giờ, có khai báo tên bot; hãng từ chối thì ngừng.
- Người dùng thử nghiệm: xin đồng ý, chỉ lưu email, xóa dữ liệu sau khi bảo vệ.
- Nhãn kiểm tra lừa đảo (F18) chỉ dựa trên danh sách cấp phép công khai; không gắn nhãn "lừa đảo" cho tổ chức cụ thể.

## 14. Câu hỏi mở [CẦN XÁC NHẬN]
1. Số thành viên nhóm và thời gian chính xác của học kỳ.
2. GVHD có yêu cầu mẫu báo cáo/công nghệ cụ thể không? Rust có được chấp nhận không?
3. Bản công khai đang dùng tên và logo thật của nhà cung cấp. GVHD có đồng ý không, hay phải ẩn danh?
4. Có người dùng thật (người quen ở Nhật, Hàn Quốc) để thử nghiệm ở tuần 1 và tuần 15 không?
