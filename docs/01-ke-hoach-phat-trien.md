# WISCHECK — KẾ HOẠCH THỰC HIỆN ĐỒ ÁN TỐT NGHIỆP

| Thuộc tính | Giá trị |
|---|---|
| Tên đề tài | **Wischeck — Web app so sánh chi phí chuyển tiền kiều hối cho người lao động Việt Nam ở nước ngoài** |
| Loại | Đồ án tốt nghiệp (sản phẩm phần mềm) |
| Nhóm thực hiện | 2–3 sinh viên *(giả định; §7 có phương án cho 1 sinh viên)* |
| Thời gian | 16 tuần (1 học kỳ) |
| Ngân sách | **≈ 0 đồng** (chỉ dùng công cụ miễn phí và free tier) |
| Công nghệ | Rust (axum, sqlx, tokio, Askama + htmx), PostgreSQL |
| Tài liệu liên quan | [02-URD.md](02-URD.md) · [03-SRS.md](03-SRS.md) · [04-API.md](04-API.md) · [openapi.yaml](openapi.yaml) |
| Quy ước | **[CẦN XÁC NHẬN]**: giả định cần kiểm chứng hoặc cần giảng viên hướng dẫn (GVHD) đồng ý |

---

## 1. Đặt vấn đề

Người lao động Việt Nam ở Nhật, Hàn, Đài Loan gửi tiền về nhà hằng tháng nhưng thường chọn kênh theo "phí ghi trên app". Phần lớn chi phí thật lại nằm ở **chênh lệch tỷ giá so với tỷ giá thị trường (FX markup)**, thứ người gửi không nhìn thấy. Ví dụ: app ghi "miễn phí" nhưng áp tỷ giá thấp hơn thị trường 1,5%, nên với 100.000 JPY người gửi thực tế mất khoảng 258.000đ.

**Wischeck** là web app giúp người gửi:
1. Xếp hạng các kênh chuyển tiền theo **số VND người nhà thực nhận**.
2. Thấy **phí ẩn bằng con số cụ thể**.
3. Theo dõi tỷ giá, nhận cảnh báo qua Telegram/Email, và dùng các công cụ tối ưu (gộp đơn, chia luồng, quy đổi lương).

Wischeck **không giữ tiền và không thực hiện giao dịch**; nó chỉ cung cấp thông tin.

## 2. Mục tiêu đồ án

### 2.1 Mục tiêu sản phẩm
Xây dựng web app chạy thật (đã triển khai lên Internet) cho hành lang **JPY→VND**, có thể mở rộng sang KRW, TWD bằng cách thêm dữ liệu.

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
| Dữ liệu nhập tay + 1 adapter tự động + nguồn tỷ giá miễn phí | Hợp đồng dữ liệu, affiliate, giao dịch thật |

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
| F03 | Biểu đồ tỷ giá 7/30 ngày | **P1** | |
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
| F06 | Ưu đãi (nhập tay) | P3 | |
| F07 | Nhắc gửi định kỳ & so với hôm qua | P3 | |
| F14 | Link theo dõi cho người nhận | P3 | |
| F18 | Kiểm tra giấy phép/lừa đảo (bản đơn giản: đối chiếu danh sách cấp phép) | P3 | |
| F09 | Hướng dẫn eKYC (2–3 bài mẫu) | P3 | |
| — | Thêm hành lang KRW→VND, TWD→VND (chỉ cần nhập dữ liệu) | P3 | |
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

| Dữ liệu | Cách lấy | Tần suất | Ghi chú |
|---|---|---|---|
| Tỷ giá thị trường (mid-market) | API tỷ giá miễn phí có VND (ví dụ ExchangeRate-API bản open access, `fawazahmed0/exchange-api`), dự phòng bằng tỷ giá công bố của Vietcombank (tham chiếu = trung bình giá mua chuyển khoản và giá bán) | Kéo mỗi 60 phút | Nguồn miễn phí thường cập nhật theo ngày → biểu đồ theo ngày; [CẦN XÁC NHẬN] điều khoản sử dụng từng nguồn |
| Lịch sử 30–90 ngày | Nạp ngược (backfill) từ endpoint lịch sử của nguồn miễn phí | 1 lần khi khởi tạo | Để biểu đồ và nhãn xu hướng có dữ liệu ngay |
| Phí & tỷ giá của 5–8 nhà cung cấp JPY→VND | **Nhập tay** trên trang quản trị từ máy tính phí công khai trên website/app; lưu ảnh chụp làm bằng chứng | 2–3 lần/tuần | Cách đáng tin nhất trong phạm vi đồ án |
| 1 adapter tự động | Chọn 1 nhà cung cấp có trang/endpoint công khai và điều khoản cho phép; dùng để minh họa kiến trúc `RateSource` | Mỗi 60 phút | Nếu không có nguồn phù hợp thì dùng adapter mô phỏng |
| **Chế độ demo** | Adapter **mô phỏng** sinh biến động tỷ giá theo kịch bản | Theo yêu cầu | Để trình diễn cảnh báo, biểu đồ, nhãn xu hướng ngay tại buổi bảo vệ |
| Giấy phép | Nhập tay từ danh sách công khai của cơ quan quản lý (FSA Nhật Bản…) | 1 lần + cập nhật khi cần | |
| Ngày lễ | Nhập CSV lịch nghỉ ngân hàng Nhật và Việt Nam năm hiện tại | 1 lần | |

> **Lưu ý về tên/logo nhà cung cấp:** bản demo nội bộ được dùng tên thật để kiểm chứng độ chính xác. Nếu công khai bản triển khai thì cân nhắc ẩn danh ("Nhà cung cấp A, B…") hoặc ghi rõ nguồn và tính chất học thuật [CẦN XÁC NHẬN với GVHD].

## 6. Kiến trúc kỹ thuật (đơn giản hóa cho đồ án)

**Nguyên tắc:** một binary Rust, một CSDL PostgreSQL. Không Redis, không message broker, không microservice.

```mermaid
flowchart LR
  U[Trình duyệt<br/>HTML + htmx + uPlot] -- HTTPS --> APP
  TG[Telegram] <--> APP
  subgraph APP["wischeck (1 binary, axum + tokio)"]
    WEB[Trang HTML<br/>Askama + htmx]
    API[JSON API /api/v1]
    SVC[Lớp service]
    CORE[[quote-engine · eta · insights<br/>thuần Rust, không IO]]
    JOBS[Job định kỳ<br/>tokio-cron-scheduler]
    NOTI[Telegram · Email]
  end
  WEB --> SVC
  API --> SVC
  SVC --> CORE
  SVC --> PG[(PostgreSQL)]
  JOBS --> SVC
  JOBS --> NOTI
  JOBS -- kéo tỷ giá --> FX[Nguồn tỷ giá miễn phí]
```

### 6.1 Lựa chọn công nghệ

| Thành phần | Lựa chọn | Lý do chọn cho đồ án |
|---|---|---|
| Web framework | `axum` + `tower-http` | Phổ biến, tài liệu tốt |
| Giao diện | **Askama** (template HTML) + **htmx** + Tailwind (CLI standalone) + **uPlot** cho biểu đồ | Ít rủi ro hơn Leptos/WASM; nhẹ cho điện thoại yếu; SEO tốt; vẫn giữ Rust ở phía server |
| CSDL | PostgreSQL 16 + `sqlx` (truy vấn kiểm tra lúc biên dịch, migrations) | Không cần TimescaleDB: chuỗi tỷ giá nhỏ, dùng index + materialized view là đủ |
| Tiền tệ | `rust_decimal` | Cấm `f64` cho tiền |
| Thời gian | `chrono` + `chrono-tz` | |
| Cache | `moka` (in-memory) | Thay cho Redis |
| Job định kỳ | `tokio-cron-scheduler` + bảng `jobs`/outbox trong Postgres | Thay cho apalis/Redis |
| Phiên đăng nhập | `tower-sessions` + store Postgres; OAuth Google (`oauth2`); OTP email | Cookie phiên đơn giản và an toàn hơn JWT cho web cùng origin |
| Rate limit | `tower_governor` (in-memory) | |
| Email | `lettre` qua SMTP của dịch vụ có free tier | |
| Telegram | Bot API qua `reqwest` (hoặc `teloxide`) | Miễn phí |
| Ảnh phiếu | Askama → SVG → `resvg` → PNG, render khi được yêu cầu, cache trên đĩa | Không cần S3 |
| OpenAPI | `utoipa` + `utoipa-scalar` | Sinh tài liệu API từ code |
| Kiểm thử | `cargo nextest`, `proptest`, `insta`, `sqlx::test`, `criterion`, `oha` (tải) | |

### 6.2 Cấu trúc Cargo workspace
```
wischeck/
├── Cargo.toml
├── crates/
│   ├── domain/         # Money, Currency, Product, FeeSchedule… (thuần)
│   ├── quote-engine/   # F01, F11, F12, F20 (thuần) — trọng tâm kiểm thử
│   ├── eta/            # ETA theo giờ chốt, ngày lễ (thuần)
│   ├── insights/       # Nhãn xu hướng F04, so với hôm qua F07 (thuần)
│   └── app/            # binary: axum (HTML + /api/v1), sqlx, jobs, telegram, email, ảnh phiếu
├── migrations/
├── templates/          # Askama
├── static/             # htmx, uPlot, CSS
├── seed/               # dữ liệu mẫu: nhà cung cấp, biểu phí, ngày lễ, giấy phép
└── docs/
```

### 6.3 Hạ tầng miễn phí [CẦN XÁC NHẬN ưu đãi hiện hành]
| Nhu cầu | Phương án (chọn 1) |
|---|---|
| Máy chủ | VM Always Free (ví dụ Oracle Cloud), credit từ GitHub Student Developer Pack (DigitalOcean/Azure for Students), hoặc free tier của Fly.io/Render |
| PostgreSQL | Chạy Docker cùng VM; hoặc free tier Neon/Supabase |
| Tên miền | Subdomain miễn phí của nền tảng, hoặc tên miền miễn phí 1 năm qua Student Pack |
| Email | Free tier của Brevo/Resend (vài trăm email/ngày) hoặc SMTP Gmail cho demo |
| CI/CD | GitHub Actions: `fmt`, `clippy`, test, build Docker, deploy |
| Theo dõi lỗi | Log `tracing` + Sentry free tier (tùy chọn) |
| Chạy cục bộ | `docker compose up` (app + Postgres) để demo dự phòng khi mất mạng |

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
| 2 | Thiết kế CSDL, dựng workspace, CI, Docker; thu thập dữ liệu 5–8 nhà cung cấp | ERD, repo chạy được, `seed/` | |
| 3–4 | `domain` + `quote-engine` (SEND/RECEIVE, phí bậc, ưu đãi) + golden/property test; `eta` | Engine đạt 100% golden test | |
| 5–6 | Trang quản trị (CRUD nhà cung cấp, sản phẩm, biểu phí, giấy phép, tỷ giá); job kéo tỷ giá + backfill | Quản trị dùng được, có dữ liệu thật | |
| 7–8 | Trang so sánh, bộ lọc, chi tiết phí, hồ sơ nhà cung cấp, biểu đồ; triển khai lên Internet | **Bản P1 chạy thật** | **Báo cáo giữa kỳ** |
| 9–10 | Đăng nhập, Telegram + Email, cảnh báo (hysteresis, khung giờ im lặng), nhãn xu hướng, chế độ demo | Cảnh báo end-to-end | |
| 11–12 | F12 chia luồng (DP + vét cạn đối chứng + benchmark), F11, F20, F13 ảnh phiếu | **Bản P2 hoàn chỉnh** | Báo cáo tiến độ |
| 13–14 | Mục P3 theo thứ tự: F14 → F06 → F07 → F18 → F09 → KRW/TWD | Tính năng tùy chọn | Đóng băng tính năng cuối tuần 14 |
| 15 | Đo độ chính xác (≥ 20 mẫu), kiểm thử tải, thử nghiệm người dùng (SUS), sửa lỗi | Bảng kết quả đánh giá | |
| 16 | Hoàn thiện báo cáo, slide, video demo dự phòng, tập bảo vệ | Báo cáo + slide + video | **Nộp & bảo vệ** |

Báo cáo được viết song song từ tuần 1; mỗi 2 tuần gửi GVHD một bản cập nhật.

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
| R2 | Không có nguồn dữ liệu nhà cung cấp tự động | Cao | Trung bình | Nhập tay là phương án chính; adapter mô phỏng để minh họa kiến trúc |
| R3 | Free tier ngủ/giới hạn, sập đúng hôm bảo vệ | Trung bình | Cao | Chạy `docker compose` cục bộ làm dự phòng; video demo quay sẵn; chế độ demo không phụ thuộc mạng ngoài |
| R4 | Phạm vi phình to | Cao | Cao | Mức P1/P2/P3/HPT rõ ràng; đóng băng tính năng cuối tuần 14 |
| R5 | Nguồn tỷ giá miễn phí chỉ cập nhật theo ngày | Cao | Thấp | Biểu đồ theo ngày; cảnh báo dựa trên lần cập nhật gần nhất; chế độ demo để trình diễn |
| R6 | Thành viên bận/không đều | Trung bình | Cao | Họp 2 lần/tuần, bảng Kanban (GitHub Projects), chia việc theo crate để ít xung đột |
| R7 | Hiểu sai dữ liệu phí của nhà cung cấp | Trung bình | Trung bình | Lưu ảnh chụp bằng chứng, đối chiếu chéo 2 người, đo độ chính xác ở tuần 15 |

## 11. Phương pháp đánh giá (dùng cho chương "Thử nghiệm & đánh giá")

| Khía cạnh | Phương pháp | Công cụ |
|---|---|---|
| Đúng đắn công thức | Golden test (bảng ví dụ SRS §3.4); property test các bất biến (tổng chi phí = phí + phí ẩn; số tiền tăng thì thực nhận không giảm trong cùng bậc phí) | `proptest`, `insta` |
| Tối ưu chia luồng | So DP với vét cạn trên bộ test nhỏ (phải trùng); đo thời gian theo số nhà cung cấp và số tiền | `criterion` |
| Độ chính xác dữ liệu | ≥ 20 mẫu: nhập cùng số tiền vào máy tính phí của nhà cung cấp và Wischeck, rồi tính sai lệch % | Bảng tính |
| Hiệu năng | Kiểm thử tải API so sánh: p50/p95/p99 ở 10/50/100 request/giây | `oha` |
| Khả dụng | 5–10 người dùng thực hiện 5 nhiệm vụ (so sánh, lọc, xem phí ẩn, đặt cảnh báo, tạo phiếu); đo tỷ lệ hoàn thành, thời gian và điểm SUS | Google Forms |
| Chất lượng mã | `clippy -D warnings`, độ phủ test | `cargo llvm-cov` |

## 12. Sản phẩm nộp & cấu trúc báo cáo

**Sản phẩm nộp:** mã nguồn (GitHub), bản triển khai trực tuyến, URD, SRS, tài liệu API + `openapi.yaml`, báo cáo đồ án, slide, video demo.

**Cấu trúc báo cáo đề xuất** [CẦN XÁC NHẬN theo mẫu của khoa]:
1. **Tổng quan:** bối cảnh kiều hối, vấn đề phí ẩn, khảo sát các giải pháp hiện có, mục tiêu và phạm vi.
2. **Cơ sở lý thuyết & công nghệ:** tỷ giá mid-market và FX markup; mô hình phí; quy hoạch động; Rust (ownership, async/tokio), axum, sqlx, htmx.
3. **Phân tích & thiết kế:** URD (use case), SRS (yêu cầu, quy tắc nghiệp vụ), kiến trúc, CSDL (ERD), thiết kế API, thuật toán.
4. **Cài đặt:** cấu trúc mã nguồn, các module chính, giao diện, triển khai.
5. **Thử nghiệm & đánh giá:** kết quả theo §11.
6. **Kết luận & hướng phát triển:** các mục HPT (đánh giá cộng đồng, nhật ký thuế, Zalo/LINE, cổng đối tác, mô hình affiliate).

**Kịch bản demo khi bảo vệ (khoảng 7 phút):**
1. Nhập 100.000 JPY, xem xếp hạng; chỉ ra app "phí 0đ" thực tế mất ~258.000đ.
2. Lọc theo "nộp tiền ở cửa hàng tiện lợi" và "nhận qua MoMo"; xem ETA khi gửi vào tối thứ Bảy.
3. Xem biểu đồ 30 ngày và nhãn "Gửi ngay hay chờ".
4. Đặt cảnh báo; bật chế độ demo đẩy tỷ giá vượt ngưỡng; tin Telegram đến trên điện thoại.
5. Chia luồng 2.000.000 JPY: so phương án DP với gửi 1 kênh.
6. Tạo phiếu gửi người nhà và chia sẻ qua Zalo.

## 13. Lưu ý đạo đức & pháp lý (mức đồ án)
- Không thực hiện hay khuyến khích giao dịch thật; mọi kết quả có dòng miễn trừ "tham khảo".
- Thu thập dữ liệu nhà cung cấp chủ yếu bằng nhập tay; nếu tự động thì chỉ từ nguồn công khai, tần suất thấp, đúng điều khoản sử dụng.
- Người dùng thử nghiệm: xin đồng ý, chỉ lưu email, xóa dữ liệu sau khi bảo vệ.
- Nhãn kiểm tra lừa đảo (F18) chỉ dựa trên danh sách cấp phép công khai; không gắn nhãn "lừa đảo" cho tổ chức cụ thể.

## 14. Câu hỏi mở [CẦN XÁC NHẬN]
1. Số thành viên nhóm và thời gian chính xác của học kỳ.
2. GVHD có yêu cầu mẫu báo cáo/công nghệ cụ thể không? Rust có được chấp nhận không?
3. Được dùng tên thật nhà cung cấp trên bản triển khai công khai hay phải ẩn danh?
4. Có người dùng thật (người quen ở Nhật) để thử nghiệm ở tuần 1 và tuần 15 không?
