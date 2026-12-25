# Wischeck

**Đồ án hết môn:** web app so sánh chi phí chuyển tiền kiều hối cho người lao động Việt Nam ở nước ngoài. Wischeck xếp hạng các kênh chuyển tiền được cấp phép theo **số VND người nhà thực nhận**, và bóc tách **phí ẩn qua tỷ giá** thành con số cụ thể.

**Bản đang chạy:** https://wischeck.tech (phiên bản `v0.6.0`, 25/12/2026)

- **Hình thái:** 1 web app (responsive, mobile-first), không app native, không API công khai cho bên thứ ba.
- **Stack:** Rust (axum · sqlx · tokio · Askama + htmx) · PostgreSQL · biểu đồ SVG tự viết. Một binary, một CSDL.
- **Dữ liệu:** thật, lấy tự động mỗi giờ từ nguồn miễn phí, cho 3 hành lang Nhật, Hàn, Trung Quốc về Việt Nam.
- **Chi phí:** ≈ 0đ (credit sinh viên, tên miền miễn phí năm đầu). **Thời gian:** 16 tuần. **Nhóm:** 2–3 sinh viên.

## Tình trạng

| Nhóm | Trạng thái tại `v0.6.0` |
|---|---|
| P1: so sánh, bộ lọc, ETA, biểu đồ, giấy phép, quản trị | Đang chạy trên web thật |
| P2: xu hướng, gộp/lẻ, chia luồng, quy đổi lương, phiếu PNG | Đang chạy trên web thật |
| P2: đăng nhập thành viên, cảnh báo Telegram/Email | **Đã gỡ khỏi web từ `v0.6.0`.** Mọi tính năng còn lại dùng được không cần tài khoản. Code và test vẫn giữ, bật lại bằng `ACCOUNTS_ENABLED=true` |
| P3: ưu đãi, kiểm tra giấy phép, hướng dẫn, tuyến Hàn và Trung Quốc | Đang chạy trên web thật. Nhắc gửi và link người nhận đã gỡ cùng phần tài khoản |
| Đánh giá: độ chính xác, tải, SUS | Chưa làm |

Chi tiết từng yêu cầu: [SRS §4](docs/03-SRS.md#4-yêu-cầu-chức-năng). Việc còn lại khi triển khai: [Kế hoạch triển khai §6](docs/06-ke-hoach-trien-khai.md#6-việc-còn-lại).

## Tài liệu

| # | Tài liệu | Nội dung |
|---|---|---|
| 1 | [Kế hoạch đồ án](docs/01-ke-hoach-phat-trien.md) | Mục tiêu, phạm vi P1/P2/P3/HPT, dữ liệu 0 đồng, kiến trúc, kế hoạch 16 tuần, tình trạng thực hiện, rủi ro, phương pháp đánh giá, kịch bản demo |
| 2 | [URD](docs/02-URD.md) | Persona, use case, tiêu chí nghiệm thu "Khi… thì…", các tiêu chí chưa đạt |
| 3 | [SRS](docs/03-SRS.md) | Công thức Quote Engine, ETA, xu hướng, chia luồng; FR-* kèm trạng thái, BR-*, mô hình dữ liệu, NFR, kiểm thử, ma trận truy vết |
| 4 | [Tài liệu API](docs/04-API.md) | API JSON đang chạy (ví dụ lấy từ web thật), các trang HTML, phần dự kiến |
| 5 | [openapi.yaml](docs/openapi.yaml) | Spec OpenAPI 3.1; mỗi operation có `x-phase` và `x-status` |
| 6 | [Quy chuẩn thiết kế frontend](docs/05-quy-chuan-thiet-ke-frontend.md) | Nền trắng, xanh dương, control góc vuông: màu, chữ, khoảng cách, component, checklist. Token: [tokens.css](docs/design/tokens.css), xem trước: [preview.html](docs/design/preview.html) |
| 7 | [Kế hoạch triển khai](docs/06-ke-hoach-trien-khai.md) | Hạ tầng đang dùng, cấu hình, tiến độ, việc còn lại, rủi ro |
| 8 | [Sổ tay triển khai](deploy/README.md) | Từng bước tạo VM, tunnel, cài, cập nhật, sao lưu, khôi phục |
| 9 | [Sơ đồ hoạt động](docs/07-so-do-trang-thai.md) | 17 state diagram (Mermaid): so sánh, thu thập dữ liệu, tỷ giá, ưu đãi, đăng nhập, cảnh báo, thông báo, phát hành |

Các mục **[CẦN XÁC NHẬN]** cần kiểm chứng hoặc cần giảng viên hướng dẫn đồng ý.

## Hành lang và cách chuyển

| Hành lang | Hãng | Nộp tiền | Người nhà nhận |
|---|---|---|---|
| Nhật Bản (JPY → VND) | DCOM | Chuyển khoản · tiền mặt tại ATM | Tài khoản ngân hàng · tiền mặt tại quầy |
| | Brastel Remit | Chuyển khoản | Tài khoản ngân hàng |
| | Wise | Chuyển khoản | Tài khoản ngân hàng |
| Hàn Quốc (KRW → VND) | E9pay | Chuyển khoản | Tài khoản ngân hàng · tiền mặt tại quầy |
| | Cross | Chuyển khoản | Tài khoản ngân hàng |
| Trung Quốc (CNY → VND) | Wise | Chuyển khoản | Tài khoản ngân hàng, có điều kiện: chỉ người không phải công dân Trung Quốc đại lục, có hồ sơ thuế, chuyển vào tài khoản đứng tên mình |

Bộ lọc khóa (ô xám) những cách chưa có hãng nào công bố giá trên hành lang đang chọn.

## Nguồn dữ liệu

| Dữ liệu | Nguồn (miễn phí, công khai) |
|---|---|
| Tỷ giá thị trường → VND | Wise Comparison API (JPY, CNY); open.er-api.com cho cả ba đồng; dự phòng và 90 ngày lịch sử: fawazahmed0/currency-api |
| Mốc "đổi qua ngân hàng" | Bảng tỷ giá XML công khai của Vietcombank (mua chuyển khoản JPY, KRW, CNY) |
| JP, CN · **Wise** | [Wise Comparison API v4](https://docs.wise.com/api-reference/comparison), 6 mức số tiền để dựng biểu phí |
| JP · **DCOM** | `sendmoney.co.jp/vi/fx-rate` và `/vi/fee-rate` (chữ trong HTML). Trang tỷ giá lỗi thì dùng tỷ giá gần nhất và giữ giờ gốc |
| JP · **Brastel Remit** | `brastelremit.jp/home` → `/eng/rates` → `/eng/fees` (chữ trong HTML). Trang không cho mở thẳng nên đi từ trang chủ; bỏ qua giờ bảo trì |
| KR · **E9pay** | JSON `e9pay.co.kr/cmm/calcExchangeRate.do` (chính trang chủ dùng), phí và hạn mức trong `/service/outbound` |
| KR · **Cross** | `crossenf.com/ko/remittance/vietnam` (chữ trong HTML), kèm ưu đãi miễn phí lần đầu nếu trang còn ghi |

Mọi nguồn được gọi tối đa 1 lần/giờ. Quy tắc thu thập từ trang của hãng (FR-ING-006):
- Chỉ các hãng đã kiểm tra điều khoản sử dụng và `robots.txt` (22–23/12/2026); `robots.txt` được đọc lại mỗi lượt.
- User-Agent `WischeckBot`, các request cách nhau ≥ 10 giây, chỉ lưu con số.
- Tỷ giá lệch > 5% so với tỷ giá thị trường phải chờ duyệt.
- Hãng từ chối truy cập (403) thì ngừng, không tìm cách vượt qua.

Đã kiểm tra nhưng không đưa vào:
- **Cần xin phép** (điều khoản cấm sử dụng/sao chép thông tin hoặc cấm robot): Seven Bank, SBI Cosmoney, SkyRemit, Bank of China, Agricultural Bank of China.
- **Không thu thập được hợp lệ** (dữ liệu chỉ qua `/api/` bị `robots.txt` cấm, POST, app, JavaScript hoặc chặn bot): SBI Remit, KyoDai/Ria, GME Remit, Hanpass, SentBe, WireBarley, Moin, Finshot, GmoneyTrans, Hana, KakaoBank, KB, Woori (tỷ giá VND chỉ qua POST).
- **Không phù hợp:** Toss (chỉ dành cho công dân Hàn Quốc), Western Union/Alipay/WeChat (không có giá công khai cho tuyến Trung Quốc → Việt Nam).

## Mã nguồn

| Crate | Vai trò |
|---|---|
| [crates/domain](crates/domain) | Kiểu dữ liệu nghiệp vụ: tiền tệ, biểu phí, tỷ giá, sản phẩm (thuần) |
| [crates/quote-engine](crates/quote-engine) | Tính thực nhận và phí ẩn, gộp/lẻ, chia luồng (quy hoạch động), quy đổi lương (thuần) |
| [crates/eta](crates/eta) | Ước tính thời điểm tiền về theo giờ chốt, múi giờ, ngày lễ (thuần) |
| [crates/insights](crates/insights) | Nhãn "Gửi ngay hay chờ", định dạng số kiểu Việt Nam (thuần) |
| [crates/app](crates/app) | Binary `wischeck`: trang HTML (Askama + htmx), JSON API `/api/v1`, thu thập dữ liệu, job nền |

## Chạy trên máy

Yêu cầu: Rust stable, PostgreSQL ≥ 14 (có extension `pg_trgm`).

```bash
cp .env.example .env            # sửa DATABASE_URL cho máy của bạn
set -a; . ./.env; set +a
cargo run -p app -- seed        # tạo hành lang, ngày lễ, hướng dẫn; kéo tỷ giá và 90 ngày lịch sử
cargo run -p app                # chạy web tại http://127.0.0.1:8080, tự kéo dữ liệu các hãng
cargo test --workspace          # test thuần + test tích hợp HTTP (cần DATABASE_URL, user có quyền tạo database)
```

| Lệnh | Việc |
|---|---|
| `wischeck serve` (mặc định) | Chạy web và job nền; tự chạy migration khi khởi động |
| `wischeck seed` | Tạo dữ liệu nền. Thêm 4 nhà cung cấp mẫu Demo A–D khi `DEMO_MODE=true` |
| `wischeck ingest` | Kéo dữ liệu Wise, Vietcombank và các hãng một lần |
| `wischeck poll-fx` | Kéo tỷ giá thị trường một lần |
| `wischeck backfill 90` | Nạp lịch sử tỷ giá 90 ngày |
| `wischeck make-admin <email> [ADMIN\|DATA_OPS]` | Cấp quyền quản trị cho email này |

- Biến môi trường: xem [.env.example](.env.example). Chạy sau HTTPS thì đặt `COOKIE_SECURE=true`, `TRUST_PROXY=true` và chỉ lắng nghe `127.0.0.1`.
- Quản trị viên vào bằng `/admin`; chỉ email đã cấp quyền bằng `make-admin` mới đăng nhập được. Chưa cấu hình SMTP thì mã OTP nằm trong log máy chủ.
- `DEMO_MODE=true` dùng để trình diễn khi không có mạng: thêm Demo A–D và nút "Chạy kịch bản demo" trong `/admin`.
- `docker compose up --build` dựng cả app và PostgreSQL ở chế độ demo (chưa build thử lần nào).

## Các trang

| Nhóm | Trang |
|---|---|
| So sánh | `/` · `/so-sanh` · `/nha-cung-cap/{slug}` · `/bieu-do/{JPY-VND, KRW-VND, CNY-VND}` · `/phuong-phap` · `/bao-sai-gia` |
| Công cụ | `/cong-cu` · `/cong-cu/gop-don` · `/cong-cu/chia-luong` · `/cong-cu/quy-doi-luong` · `/c/{id}/phieu` (ảnh PNG gửi người nhà) |
| Nội dung | `/uu-dai` · `/kiem-tra` · `/huong-dan` |
| Tài khoản *(tắt mặc định, cần `ACCOUNTS_ENABLED=true`)* | `/dang-nhap` · `/tai-khoan` · `/tai-khoan/canh-bao` · `/tai-khoan/nhac-nho` · `/tai-khoan/nguoi-nhan` · `/r/{token}` (trang cho người nhận) |
| Quản trị | `/admin`: nhà cung cấp, giấy phép, sản phẩm, biểu phí, tỷ giá (maker–checker), ưu đãi, ngày lễ, báo sai giá, hướng dẫn, danh sách cấp phép, người dùng, nhật ký |

API JSON nằm dưới `/api/v1`: xem [docs/04-API.md](docs/04-API.md).

## Phát hành

1. Đẩy lên `main`: GitHub Actions chạy `fmt`, `clippy`, test với PostgreSQL và kiểm tra quy chuẩn giao diện.
2. Gắn tag `v*`: workflow Release chạy test, build binary Linux x86_64 và đính gói `.tar.gz` vào GitHub Release.
3. Trên máy chủ chạy `install.sh` với gói đó; lỗi thì tự quay lại bản trước. Xem [deploy/README.md](deploy/README.md#5-cập-nhật-phiên-bản).

## Lộ trình

| Tuần | Mức | Nội dung |
|---|---|---|
| 1–8 | **P1: Lõi** | Engine "thực nhận" và phí ẩn, bộ lọc, ETA, biểu đồ, nhãn giấy phép, quản trị (*báo cáo giữa kỳ*) |
| 9–12 | **P2: Mở rộng** | Đăng nhập, cảnh báo Telegram/Email, xu hướng, chia luồng, gộp/lẻ, quy đổi lương, phiếu gửi người nhà |
| 13–14 | P3: Tùy chọn | Link cho người nhận, ưu đãi, nhắc gửi, kiểm tra giấy phép, hướng dẫn eKYC, tuyến Hàn và Trung Quốc |
| 15–16 | — | Đánh giá (độ chính xác, hiệu năng, SUS), báo cáo, slide, bảo vệ |
| — | HPT | Tuyến Đài Loan, đánh giá cộng đồng, nhật ký thuế, kiểm tra hồ sơ, hỏi đáp, Zalo/LINE/Messenger, cổng đối tác |
