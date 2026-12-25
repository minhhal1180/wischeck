# Kế hoạch triển khai (deploy) Wischeck

> Bổ sung cho mục 6.3 "Hạ tầng" của [Kế hoạch đồ án](01-ke-hoach-phat-trien.md). Từng bước thao tác: [deploy/README.md](../deploy/README.md).
> Cập nhật 23/12/2026, theo bản `v0.6.0`. Mục **[CẦN XÁC NHẬN]** là điều kiện của nhà cung cấp, có thể đã đổi.

## 1. Mục tiêu và ràng buộc

| Hạng mục | Yêu cầu |
|---|---|
| Địa chỉ | Một URL cố định, có HTTPS, dùng cho báo cáo giữa kỳ (tuần 8) và buổi bảo vệ |
| Chi phí | 0–300.000đ cho cả đồ án |
| Hoạt động liên tục | Job nền chạy 24/7: thu thập dữ liệu mỗi giờ, gửi thông báo mỗi 10 giây, nhắc gửi mỗi 15 phút. **Máy chủ không được "ngủ"** |
| Thành phần | 1 binary `wischeck` + PostgreSQL ≥ 14 + thư mục `static/`, `assets/fonts/`. Template và migration nằm sẵn trong binary |
| Bảo mật | Chỉ mở cổng SSH; web đi qua Cloudflare Tunnel; bí mật nằm trong file môi trường quyền `640`, không commit |
| Phục hồi | Sao lưu CSDL hằng ngày, đã thử khôi phục ít nhất 1 lần trước bảo vệ |

## 2. Hiện trạng (23/12/2026)

| Thành phần | Đang dùng |
|---|---|
| Địa chỉ | **https://wischeck.tech**, chạy `v0.6.0` |
| Máy chủ | Azure for Students: VM `wischeck`, vùng East Asia, Standard_B2ats_v2 (2 vCPU, 1 GiB RAM, 1 GB swap), Ubuntu 24.04 x64 |
| Mức dùng | RAM khoảng 300/837 MB cho cả máy; đĩa 3,9/29 GB |
| CSDL | PostgreSQL 16 trên cùng máy, chỉ nhận kết nối cục bộ, xác thực `peer` qua unix socket (không có mật khẩu) |
| Đường vào web | Cloudflare Tunnel `wischeck-prod`, quản lý từ dashboard. VM chỉ mở cổng 22 |
| Tên miền | `wischeck.tech`, đăng ký qua Namify, miễn phí năm đầu theo GitHub Student Pack; DNS ở Cloudflare (gói Free) |
| Build | GitHub Actions trong repo private; không build trên VM |
| Dữ liệu | `DEMO_MODE=false`: chỉ dữ liệu thật, kéo mỗi giờ |

Chưa có: SMTP, Google OAuth, bot Telegram, bản sao lưu ngoài máy, giám sát uptime. Xem [mục 6](#6-việc-còn-lại).

## 3. Lý do chọn hạ tầng

| Phương án | Kết luận | Lý do |
|---|---|---|
| **VM riêng + Cloudflare Tunnel** | **Đang dùng** | Có quyền root, systemd, sao lưu; job nền chạy 24/7; không mở cổng web nào |
| Máy lab của trường + quick tunnel | Đã dùng để xem thử (22/12/2026), đã tắt | Máy dùng chung, không có quyền root; URL đổi mỗi lần khởi động lại |
| PaaS gói miễn phí (Render, Koyeb… + Neon/Supabase) | Không dùng | Gói miễn phí thường ngủ khi không có truy cập, nên job nền dừng [CẦN XÁC NHẬN] |

Ghi chú khi chọn VM và tên miền:
- **Azure for Students:** credit 100 USD, hết hạn 08/06/2027. Gói này chỉ cho tạo tài nguyên ở một số vùng; với tài khoản của nhóm là Central India, East Asia, Indonesia Central, Japan West, Korea Central. Cỡ B1s không còn trong danh sách chọn được, nên dùng B2ats_v2.
- **DigitalOcean** không còn trong GitHub Student Pack lúc đăng ký (12/2026).
- **Tên miền `.tech`** miễn phí 1 năm. Trước khi hết hạn cần quyết định gia hạn hay đổi tên miền [CẦN XÁC NHẬN giá gia hạn].

## 4. Kiến trúc triển khai

```
Trình duyệt ──HTTPS──▶ Cloudflare (DNS, TLS, chống DDoS cơ bản)
                              │  tunnel (VM tự kết nối ra ngoài, không mở cổng web)
                              ▼
        VM Ubuntu ── cloudflared (systemd)
                     └▶ wischeck serve  127.0.0.1:8080  (systemd, user `wischeck`)
                          ├▶ PostgreSQL 16  (unix socket, xác thực peer)
                          ├▶ /opt/wischeck/current/{static,assets}   (tài nguyên của bản đang chạy)
                          ├▶ /var/lib/wischeck/cards                 (cache ảnh phiếu 30 ngày)
                          └──HTTPS──▶ Wise, Vietcombank, open.er-api, DCOM, Brastel, E9pay, Cross (mỗi giờ)
        cron 02:00 UTC ── pg_dump ──▶ /var/backups/wischeck (giữ 7 bản) ──rclone (tùy chọn)──▶ kho ngoài máy
```

Gói cài đặt là một file `wischeck-<phiên bản>-x86_64-linux.tar.gz` gồm binary, `static/`, `assets/fonts/`, `deploy/`.

**Biến môi trường production** (`/etc/wischeck/wischeck.env`, chủ sở hữu `root:wischeck`, quyền `640`):

| Biến | Giá trị đang dùng | Ghi chú |
|---|---|---|
| `DATABASE_URL` | `postgres://wischeck@localhost/wischeck?host=/var/run/postgresql` | Không có mật khẩu |
| `BIND_ADDR` | `127.0.0.1:8080` | Chỉ cloudflared gọi vào |
| `PUBLIC_BASE_URL` | `https://wischeck.tech` | Dùng cho OAuth, QR trên phiếu, link trong tin nhắn |
| `COOKIE_SECURE` / `TRUST_PROXY` | `true` / `true` | IP thật lấy từ `CF-Connecting-IP` để giới hạn tần suất đúng người |
| `RATE_LIMIT_HEAVY` / `RATE_LIMIT_GET` | `60` / `600` | Request/phút/IP (NFR-13) |
| `DEMO_MODE` | `false` | Bật thì thêm nhà cung cấp mẫu Demo A–D |
| `FX_POLL` | `true` | Bật toàn bộ việc thu thập dữ liệu mỗi giờ |
| `STATIC_DIR`, `FONT_DIR` | `/opt/wischeck/current/static`, `/opt/wischeck/current/assets/fonts` | Đi theo bản đang chạy |
| `CARD_CACHE_DIR` | `/var/lib/wischeck/cards` | |
| `ACCOUNTS_ENABLED` | *(không đặt, tức `false`)* | `true` để mở lại đăng nhập thành viên, cảnh báo, nhắc gửi, link người nhận |
| `SMTP_*` | *(trống)* | Gửi OTP và cảnh báo. Dự kiến dùng Brevo hoặc Resend; cần xác minh tên miền gửi (SPF/DKIM) |
| `GOOGLE_CLIENT_ID/SECRET` | *(trống)* | Redirect URI: `https://wischeck.tech/dang-nhap/google/callback` |
| `TELEGRAM_BOT_TOKEN/USERNAME`, `TELEGRAM_WEBHOOK_SECRET` | *(trống)* | Có HTTPS nên dùng webhook `/api/v1/webhooks/telegram`; để trống `TELEGRAM_WEBHOOK_SECRET` thì bot chạy long polling |

## 5. Tiến độ

### Giai đoạn 0. Chốt quyết định
- [x] Chọn và đăng ký VM (Azure for Students).
- [x] Đăng ký tên miền, chuyển DNS về Cloudflare.
- [ ] GVHD trả lời câu hỏi số 3 trong [Kế hoạch đồ án §14](01-ke-hoach-phat-trien.md#14-câu-hỏi-mở-cần-xác-nhận): bản công khai **đang dùng tên và logo thật** của nhà cung cấp.

### Giai đoạn 1. Chuẩn bị trong repo
- [x] `deploy/setup-server.sh`, `install.sh`, `wischeck.service`, `wischeck-admin`, `backup.sh`, `wischeck.env.example`.
- [x] Workflow `ci.yml` và `release.yml`.
- [x] Viết `Dockerfile` và `docker-compose.yml`.
- [ ] Chạy thử bản Docker (chưa build lần nào).

### Giai đoạn 2. Dựng máy
- [x] Cập nhật hệ điều hành, `ufw` chỉ mở 22, SSH chỉ dùng khóa, `unattended-upgrades`, swap 1 GB.
- [x] PostgreSQL 16, user và CSDL `wischeck`.
- [x] `cloudflared` chạy như dịch vụ systemd, tunnel gắn với `wischeck.tech`.

### Giai đoạn 3. Đưa ứng dụng lên
- [x] Cài bằng `install.sh`, nạp dữ liệu nền và 90 ngày tỷ giá, cấp quyền admin.
- [x] Chuyển sang dữ liệu thật (từ `v0.2.1`), thêm tuyến Hàn và Trung Quốc (từ `v0.4.0`).
- [x] Kiểm tra sau deploy: `/healthz`, so sánh cả 3 hành lang, bộ lọc, ưu đãi.
- [ ] Đăng nhập bằng OTP gửi qua email thật; Google OAuth; tin Telegram.

### Giai đoạn 4. Vận hành
- [x] Cập nhật phiên bản bằng tag và `install.sh`; quay lui bằng cách đổi symlink `current`.
- [ ] Sao lưu hằng ngày. **Đang không chạy**, xem mục 6.
- [ ] Bản sao ngoài máy, thử khôi phục, giám sát uptime.

### Giai đoạn 5. Trước buổi bảo vệ (tuần 15–16)
- [ ] Đóng băng tính năng. Gắn tag `v1.0.0` và deploy bản này.
- [ ] Sao lưu thủ công và tải bản sao về laptop.
- [ ] Chạy `docker compose up` trên laptop ở chế độ demo để có bản dự phòng.
- [ ] Quay sẵn video demo. Chạy thử kịch bản demo trên bản Docker (nút trong `/admin` chỉ có khi `DEMO_MODE=true`).
- [ ] Đo hiệu năng: thời gian phản hồi của trang so sánh, mức dùng RAM và CPU.

## 6. Việc còn lại

Xếp theo mức ảnh hưởng.

| # | Việc | Vì sao | Cách làm |
|---|---|---|---|
| 1 | **Sửa sao lưu hằng đêm** | Cron báo `bad minute` và bỏ qua cả file `/etc/cron.d/wischeck`, vì dòng `RCLONE_REMOTE=` để trống là sai cú pháp. Từ 22/12/2026 mới có một bản sao, do chạy tay | Xóa dòng đó hoặc điền giá trị, rồi kiểm tra log cron: [deploy/README.md §6](../deploy/README.md#6-sao-lưu-và-khôi-phục). `install.sh` cũng cần sửa vì tạo ra dòng này |
| 2 | Cấu hình SMTP hoặc Google OAuth | Từ `v0.6.0` chỉ còn cần cho quản trị viên: mã OTP đang nằm trong log máy chủ | Điền `SMTP_*` hoặc `GOOGLE_*`, khởi động lại dịch vụ |
| 3 | Bật **Always Use HTTPS** trên Cloudflare | `http://wischeck.tech` đang trả trang luôn, không chuyển sang HTTPS | Dashboard → tên miền → SSL/TLS → Edge Certificates |
| 4 | Đổi token của tunnel | Token từng được gửi qua kênh chat khi cài đặt | Tạo lại token trên dashboard, cài lại `cloudflared` |
| 5 | Đưa bản sao lưu ra ngoài máy và thử khôi phục | Mất VM là mất dữ liệu | rclone tới Google Drive của nhóm; khôi phục vào một CSDL tạm, ghi lại thời gian |
| 6 | Giám sát uptime | Hiện không ai được báo khi web lỗi | Dịch vụ miễn phí gọi `/healthz` mỗi 5 phút |
| 7 | Bot Telegram | Chỉ cần nếu bật lại `ACCOUNTS_ENABLED` | BotFather; điền `TELEGRAM_*`; đăng ký webhook |
| 8 | Thử bản Docker | Là phương án dự phòng khi bảo vệ (rủi ro R3) | `docker compose up --build` trên laptop |

## 7. Lịch gắn với kế hoạch 16 tuần

| Tuần | Việc |
|---|---|
| 7–8 | Giai đoạn 0–3, đưa P1 lên URL chính thức → **báo cáo giữa kỳ** |
| 9–14 | Mỗi đợt tính năng xong: gắn tag rồi deploy. Bật SMTP, OAuth, Telegram |
| 15–16 | Giai đoạn 5 |

Giai đoạn 0–3 đã xong sớm, ngày 22/12/2026.

## 8. Rủi ro riêng của việc triển khai

| Rủi ro | Cách xử lý |
|---|---|
| Hết credit hoặc hết hạn gói Azure (08/06/2027) | Đặt cảnh báo chi phí; sao lưu rồi chuyển sang VPS khác bằng cùng bộ script `deploy/` |
| VM 1 GiB RAM không đủ để biên dịch Rust | Không build trên VM: build trên GitHub Actions và chỉ chép gói lên |
| Mất dữ liệu | Sao lưu hằng ngày ra ngoài máy, đã thử khôi phục (việc 1 và 5 ở mục 6) |
| Lộ bí mật (token bot, mật khẩu SMTP, token tunnel) | File môi trường quyền `640`; không commit; đổi ngay nếu lộ |
| Bị dội request | Giới hạn tần suất theo IP của ứng dụng (NFR-13) cộng lớp chống DDoS cơ bản của Cloudflare |
| Nguồn tỷ giá miễn phí ngừng hoạt động | Có 3 nguồn. Tỷ giá tham chiếu quá 36 giờ thì ẩn phần phí ẩn (BR-05) |
| Hãng đổi trang hoặc từ chối truy cập | Lỗi của một hãng không ảnh hưởng hãng khác. Giá cũ hiện nhãn "có thể đã thay đổi", quá 7 ngày thì loại khỏi so sánh (BR-06). Bị trả 403 thì ngừng gọi |
