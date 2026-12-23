# Wischeck

**Đồ án tốt nghiệp:** web app so sánh chi phí chuyển tiền kiều hối cho người lao động Việt Nam ở nước ngoài. Wischeck xếp hạng các kênh chuyển tiền được cấp phép theo **số VND người nhà thực nhận**, và bóc tách **phí ẩn qua tỷ giá** thành con số cụ thể.

- **Hình thái:** 1 web app (responsive, mobile-first), không app native, không API công khai.
- **Stack:** Rust (axum · sqlx · tokio · Askama + htmx · uPlot) · PostgreSQL. Một binary, một CSDL.
- **Chi phí:** ≈ 0đ (free tier, credit sinh viên). **Thời gian:** 16 tuần. **Nhóm:** 2–3 sinh viên.

## Tài liệu

| # | Tài liệu | Nội dung |
|---|---|---|
| 1 | [Kế hoạch đồ án](docs/01-ke-hoach-phat-trien.md) | Mục tiêu sản phẩm và học thuật, phạm vi P1/P2/P3/HPT, dữ liệu 0 đồng, kiến trúc, phân công, kế hoạch 16 tuần, rủi ro, phương pháp đánh giá, cấu trúc báo cáo, kịch bản demo |
| 2 | [URD](docs/02-URD.md) | Persona, use case có mức ưu tiên, tiêu chí nghiệm thu "Khi… thì…" |
| 3 | [SRS](docs/03-SRS.md) | Công thức Quote Engine (golden test), ETA, xu hướng, chia luồng (quy hoạch động); FR-*, BR-*, mô hình dữ liệu, NFR, kiểm thử, ma trận truy vết |
| 4 | [API docs](docs/04-API.md) | Quy ước, xác thực bằng cookie phiên, endpoint theo mức ưu tiên, ví dụ |
| 5 | [openapi.yaml](docs/openapi.yaml) | Spec OpenAPI 3.1; mỗi operation có `x-phase` |
| 6 | [Quy chuẩn thiết kế frontend](docs/05-quy-chuan-thiet-ke-frontend.md) | Nền trắng, xanh dương kiểu Facebook, góc vuông cho control: màu (kèm tương phản WCAG), chữ, khoảng cách, bo góc, component, Tailwind, checklist review. Token: [docs/design/tokens.css](docs/design/tokens.css), xem trước: [docs/design/preview.html](docs/design/preview.html) |
| 7 | [Kế hoạch triển khai](docs/06-ke-hoach-trien-khai.md) | Chọn nơi chạy (VM riêng + Cloudflare Tunnel), kiến trúc, biến môi trường production, các bước, sao lưu, giám sát, lịch theo tuần |

Các mục **[CẦN XÁC NHẬN]** cần kiểm chứng hoặc cần giảng viên hướng dẫn đồng ý.

## Chạy dự án

Cấu trúc mã nguồn (Cargo workspace):

| Crate | Vai trò |
|---|---|
| [crates/domain](crates/domain) | Kiểu dữ liệu nghiệp vụ: tiền tệ, biểu phí, tỷ giá, sản phẩm (thuần) |
| [crates/quote-engine](crates/quote-engine) | Tính thực nhận & phí ẩn, gộp/lẻ, chia luồng (quy hoạch động), quy đổi lương (thuần) |
| [crates/eta](crates/eta) | Ước tính thời điểm tiền về theo giờ chốt, múi giờ, ngày lễ (thuần) |
| [crates/insights](crates/insights) | Nhãn "Gửi ngay hay chờ", định dạng số kiểu Việt Nam (thuần) |
| [crates/app](crates/app) | Binary `wischeck`: trang HTML (Askama + htmx), JSON API `/api/v1`, job nền |

Yêu cầu: Rust stable, PostgreSQL ≥ 14.

```bash
cp .env.example .env            # sửa DATABASE_URL cho máy của bạn
set -a; . ./.env; set +a
cargo run -p app -- seed        # tạo dữ liệu mẫu + kéo tỷ giá thật và 90 ngày lịch sử
cargo run -p app                # chạy web tại http://127.0.0.1:8080
cargo test --workspace          # test thuần + test tích hợp HTTP (cần DATABASE_URL, user có quyền tạo database)
```

Lệnh khác: `wischeck poll-fx` (kéo tỷ giá một lần), `wischeck ingest` (kéo dữ liệu thật một lần), `wischeck backfill 90` (nạp lịch sử).

**Hành lang:** Nhật Bản (JPY → VND), Hàn Quốc (KRW → VND), Trung Quốc (CNY → VND).

**Nguồn dữ liệu (miễn phí, công khai):**

| Dữ liệu | Nguồn | Cập nhật |
|---|---|---|
| Tỷ giá thị trường JPY/KRW/CNY → VND | Wise Comparison API (JPY, CNY, thời gian thực); open.er-api.com, dự phòng fawazahmed0/currency-api (kèm 90 ngày lịch sử, tự nạp cho hành lang mới) | Mỗi giờ |
| Mốc "đổi qua ngân hàng" | Bảng tỷ giá XML công khai của Vietcombank (mua chuyển khoản JPY, KRW, CNY) | Mỗi giờ |
| JP · **Wise** | [Wise Comparison API v4](https://docs.wise.com/api-reference/comparison), 6 mức số tiền để dựng biểu phí | Mỗi giờ |
| JP · **DCOM** | `sendmoney.co.jp/vi/fx-rate`, `/vi/fee-rate` (chữ trong HTML): nộp bằng chuyển khoản hoặc tiền mặt tại ATM, nhận vào tài khoản hoặc tiền mặt. Trang tỷ giá lỗi thì dùng tỷ giá gần nhất, giữ giờ gốc | Mỗi giờ |
| JP · **Brastel Remit** | `brastelremit.jp/home` → `/eng/rates` → `/eng/fees` (chữ trong HTML; trang không cho mở thẳng nên đi từ trang chủ; bỏ qua giờ bảo trì) | Mỗi giờ |
| KR · **E9pay** | JSON `e9pay.co.kr/cmm/calcExchangeRate.do` (GET, chính trang chủ dùng) + phí/hạn mức chữ trong `/service/outbound`: nhận vào tài khoản hoặc tiền mặt | Mỗi giờ |
| KR · **Cross** | `crossenf.com/ko/remittance/vietnam` (chữ trong HTML), kèm ưu đãi miễn phí lần đầu nếu trang còn ghi | Mỗi giờ |
| CN · **Wise** (CNY) | Wise Comparison API v4 — kèm điều kiện: chỉ người không phải công dân Trung Quốc đại lục, có hồ sơ thuế, chuyển vào tài khoản đứng tên mình | Mỗi giờ |

Thu thập HTML/JSON theo FR-ING-006: chỉ các hãng đã kiểm tra điều khoản sử dụng và `robots.txt` (22–23/12/2026), User-Agent `WischeckBot`, kiểm tra `robots.txt` mỗi lượt, cách nhau ≥ 10 giây, tối đa 1 lần/giờ, chỉ lưu con số. Tỷ giá lệch > 5% so với tỷ giá thị trường vào trạng thái chờ duyệt.

Đã kiểm tra nhưng không đưa vào:
- Cần xin phép (điều khoản cấm sử dụng/sao chép thông tin hoặc cấm robot): Seven Bank, SBI Cosmoney, SkyRemit, Bank of China, Agricultural Bank of China.
- Không thu thập được hợp lệ (dữ liệu chỉ qua `/api/` bị `robots.txt` cấm, POST, app, JavaScript hoặc chặn bot): SBI Remit, KyoDai/Ria, GME Remit, Hanpass, SentBe, WireBarley, Moin, Finshot, GmoneyTrans, Hana, KakaoBank, KB, Woori (tỷ giá VND chỉ qua POST), Toss (chỉ dành cho công dân Hàn Quốc), Western Union/Alipay/WeChat (không có giá công khai cho tuyến Trung Quốc → Việt Nam).

`DEMO_MODE=true` thêm 4 nhà cung cấp mẫu Demo A–D để trình diễn khi không có mạng.

Lệnh `wischeck make-admin <email> [ADMIN|DATA_OPS]` cấp quyền quản trị (người đó đăng nhập bằng email này).
Khi chưa cấu hình SMTP, mã OTP đăng nhập được ghi vào log máy chủ.

Bản chạy demo nên build release (`cargo build --release -p app`) và đặt sau HTTPS (ví dụ Cloudflare
Tunnel) với `COOKIE_SECURE=true`, `TRUST_PROXY=true`, `BIND_ADDR=127.0.0.1:…`. Máy chủ tự áp dụng
giới hạn tần suất theo IP (NFR-13), cache kết quả so sánh 60 giây (FR-CAL-007) và cache ảnh phiếu
30 ngày (FR-CARD-003). htmx 2.0.4 (giấy phép 0BSD) được đóng gói sẵn trong `static/js`, không cần CDN.

| Nhóm | Trang |
|---|---|
| So sánh (P1) | `/` · `/so-sanh` · `/nha-cung-cap/{slug}` · `/bieu-do/JPY-VND` · `/phuong-phap` · `/bao-sai-gia` |
| Công cụ (P2) | `/cong-cu` · `/cong-cu/gop-don` · `/cong-cu/chia-luong` · `/cong-cu/quy-doi-luong` · `/c/{id}/phieu` (ảnh PNG gửi người nhà) |
| Tài khoản (P2–P3) | `/dang-nhap` (OTP email, Google) · `/tai-khoan` · `/tai-khoan/canh-bao` · `/tai-khoan/nhac-nho` · `/tai-khoan/nguoi-nhan` · `/r/{token}` (trang cho người nhận) |
| Nội dung (P3) | `/uu-dai` · `/kiem-tra` · `/huong-dan` |
| Quản trị (P1) | `/admin` · nhà cung cấp, giấy phép, sản phẩm, biểu phí, tỷ giá (maker–checker), ưu đãi, ngày lễ, báo sai giá, hướng dẫn, danh sách cấp phép, người dùng, nhật ký · nút "Chạy kịch bản demo" khi `DEMO_MODE=true` |

API JSON: `/api/v1/quotes/compare`, `/api/v1/rates/mid/history`, `/api/v1/rates/trend`, `/api/v1/tools/{batch-vs-single,split-transfer,salary-convert}` — xem [docs/04-API.md](docs/04-API.md). Thông báo: Telegram (long polling hoặc webhook) và Email; xem `.env.example`.

## Lộ trình

| Tuần | Mức | Nội dung |
|---|---|---|
| 1–8 | **P1 — Lõi** | Engine "thực nhận" & phí ẩn, bộ lọc & ETA, biểu đồ tỷ giá, nhãn giấy phép, trang quản trị (JPY→VND) — *báo cáo giữa kỳ* |
| 9–12 | **P2 — Mở rộng** | Đăng nhập, cảnh báo Telegram/Email, nhãn xu hướng, chia luồng (DP), gộp/lẻ, quy đổi lương, phiếu gửi người nhà |
| 13–14 | P3 — Tùy chọn | Link cho người nhận, ưu đãi, nhắc gửi, kiểm tra giấy phép, hướng dẫn eKYC, thêm KRW/TWD |
| 15–16 | — | Đánh giá (độ chính xác, hiệu năng, SUS), báo cáo, slide, bảo vệ |
| — | HPT | Đánh giá cộng đồng, nhật ký thuế, kiểm tra hồ sơ, hỏi đáp, Zalo/LINE/Messenger, cổng đối tác |
