# Kế hoạch triển khai (deploy) Wischeck

> Bổ sung cho mục 6.3 "Hạ tầng miễn phí" của [Kế hoạch đồ án](01-ke-hoach-phat-trien.md).
> Các mục **[CẦN XÁC NHẬN]** là ưu đãi hoặc điều kiện của nhà cung cấp, có thể đã đổi: kiểm tra lại lúc đăng ký.

## 1. Mục tiêu và ràng buộc

| Hạng mục | Yêu cầu |
|---|---|
| Địa chỉ | Một URL cố định, có HTTPS, dùng cho báo cáo giữa kỳ (tuần 8) và buổi bảo vệ |
| Chi phí | 0–300.000đ cho cả đồ án (chủ yếu là tên miền, nếu mua) |
| Hoạt động liên tục | Job nền chạy 24/7: kéo tỷ giá mỗi giờ, gửi thông báo mỗi 10 giây, nhắc gửi mỗi 15 phút. **Máy chủ không được "ngủ"** |
| Thành phần | 1 binary `wischeck` + PostgreSQL ≥ 14 + thư mục `static/`, `assets/fonts/`. Template và migration đã nằm sẵn trong binary |
| Bảo mật | Chỉ mở cổng SSH; web đi qua Cloudflare Tunnel; bí mật nằm trong file môi trường quyền `600`, không commit |
| Phục hồi | Sao lưu CSDL hằng ngày, đã thử khôi phục ít nhất 1 lần trước bảo vệ |

## 2. Hiện trạng (22/12/2026)

- Web chạy trên máy lab `bcseserver1` (tài khoản dùng chung `research01`), PostgreSQL 14 chạy ở mức người dùng, bản build release.
- Truy cập công khai qua **Cloudflare quick tunnel** (`*.trycloudflare.com`):
  - URL đổi mỗi lần khởi động lại.
  - Cloudflare không cam kết thời gian hoạt động cho quick tunnel.
  - Chỉ hợp để xem thử.
- Vào máy lab phải qua cổng SSH của phòng lab, cần mật khẩu, và mật khẩu có thể bị từ chối. Không tự động hóa deploy được.
- Chưa có: tên miền, SMTP, Google OAuth, bot Telegram, sao lưu, giám sát, `Dockerfile`/`docker compose` dự phòng.

## 3. Lựa chọn nơi chạy

| Phương án | Chi phí | Ưu điểm | Nhược điểm |
|---|---|---|---|
| **A. Máy lab + Cloudflare named tunnel** | 0đ (+ tên miền) | Đang chạy sẵn; không cần đăng ký gì thêm | Máy dùng chung, không có quyền root, không cài được systemd hệ thống. Phụ thuộc lịch bảo trì của lab và cổng SSH. Không làm CI/CD được |
| **B. VM riêng + Cloudflare named tunnel** (đề xuất) | 0đ nếu dùng VM Always Free hoặc credit sinh viên | Có quyền root, systemd, sao lưu, CI/CD. Không mở cổng web nào. Giống môi trường thật, dễ trình bày trong báo cáo | Phải tự quản trị: cập nhật hệ điều hành, sao lưu. Đăng ký VM miễn phí thường cần thẻ thanh toán để xác minh |
| C. PaaS free tier (Render, Koyeb… + Neon/Supabase) | 0đ | Không phải quản trị máy | Gói miễn phí thường **ngủ khi không có truy cập**: job nền dừng, lần mở đầu chậm vài chục giây. CSDL miễn phí có thể hết hạn hoặc giới hạn dung lượng [CẦN XÁC NHẬN]. Không hợp với kiến trúc có job 24/7 |

**Đề xuất:**
- **B là môi trường chính (production).**
- **A là môi trường staging** để thử trước khi lên B, và là phương án dự phòng.
- Bỏ phương án C.

Nguồn VM cho phương án B, theo thứ tự ưu tiên:
1. **Oracle Cloud Always Free**: VM ARM Ampere miễn phí lâu dài [CẦN XÁC NHẬN cấu hình và vùng còn trống]. Binary phải build cho `aarch64`.
2. **Credit từ GitHub Student Developer Pack** (DigitalOcean, Azure for Students) [CẦN XÁC NHẬN mức credit hiện hành]. VM x86_64 nhỏ nhất (1 vCPU, 1–2 GB RAM) là đủ.
3. VPS giá rẻ trong nước (khoảng 50–100.000đ/tháng), nếu hai nguồn trên không đăng ký được.

Cấu hình tối thiểu: 1 vCPU, 1 GB RAM (thêm 1 GB swap), 10 GB đĩa, Ubuntu 24.04 LTS.

> **Cập nhật (22/12/2026):**
> - DigitalOcean đã rời Student Pack: ưu đãi kết thúc sau 31/7/2026.
> - Đề xuất thay thế: **Azure for Students**. Ưu đãi gồm 100 USD dùng trong 12 tháng, không cần thẻ, xác minh bằng email trường, kèm 750 giờ/tháng VM B1s (1 vCPU, 1 GiB) miễn phí trong 12 tháng [CẦN XÁC NHẬN lúc đăng ký]. Vùng Southeast Asia (Singapore), binary build cho `x86_64` trên GitHub Actions.
> - Phương án phụ: **Heroku** trong Student Pack, 13 USD/tháng trong 24 tháng, cần thẻ. Dyno Basic (không ngủ) + Postgres Essential-0 vừa với hạn mức; có sẵn HTTPS trên subdomain `herokuapp.com`. Đĩa không lưu lâu dài, nên cache ảnh phiếu bị xóa mỗi lần khởi động lại.

**Tên miền:**
- Một subdomain cố định trên tên miền nhóm sở hữu (ví dụ `wischeck.<ten-mien>`), quản lý DNS bằng Cloudflare (gói Free).
- Nguồn tên miền, theo thứ tự đề xuất:
  1. **`.tech` miễn phí 1 năm trong Student Pack**: đăng ký nhanh, không cần eKYC, đổi nameserver sang Cloudflare được. Giá gia hạn từ năm thứ 2 có thể cao, nhưng đồ án chỉ cần năm đầu.
  2. **Name.com miễn phí 1 năm trong Student Pack**: chọn trong danh sách đuôi được hỗ trợ (danh sách thay đổi theo thời gian, thường không có `.com`).
  3. **`.id.vn` của VNNIC**: miễn phí 2 năm cho công dân 18–23 tuổi, qua eKYC bằng CCCD, gia hạn khoảng 50.000đ/năm. Hợp nếu muốn giữ lâu dài, nhưng tên miền đứng tên cá nhân. Chương trình công bố cho giai đoạn 2024–2025 [CẦN XÁC NHẬN còn mở].
  4. Không có tên miền: subdomain miễn phí của DuckDNS trỏ về IP droplet, HTTPS bằng Caddy + Let's Encrypt. Không dùng được Cloudflare Tunnel; phải mở cổng 80/443.

## 4. Kiến trúc triển khai

```
Trình duyệt ──HTTPS──▶ Cloudflare (DNS, TLS, chống DDoS cơ bản)
                              │  tunnel (kết nối ra ngoài, VM không mở cổng web)
                              ▼
        VM Ubuntu ── cloudflared (systemd)
                     └▶ wischeck serve  127.0.0.1:8080  (systemd, user `wischeck`)
                          ├▶ PostgreSQL 16  127.0.0.1:5432
                          ├▶ /opt/wischeck/{static,assets}   (tài nguyên)
                          └▶ /var/lib/wischeck/cards         (cache ảnh phiếu 30 ngày)
        cron 02:00 ── pg_dump ──▶ /var/backups/wischeck (giữ 7 ngày) ──rclone──▶ kho ngoài máy
```

Gói cài đặt là một file `wischeck-<phiên bản>-<kiến trúc>.tar.gz` gồm binary, `static/`, `assets/fonts/`, `deploy/` (file mẫu systemd và cấu hình).

**Biến môi trường production** (`/etc/wischeck/wischeck.env`, chủ sở hữu `root:wischeck`, quyền `640`):

| Biến | Giá trị | Ghi chú |
|---|---|---|
| `BIND_ADDR` | `127.0.0.1:8080` | Chỉ cloudflared gọi vào |
| `PUBLIC_BASE_URL` | `https://wischeck.<ten-mien>` | Dùng cho OAuth, QR trên phiếu, link trong tin nhắn |
| `COOKIE_SECURE` / `TRUST_PROXY` | `true` / `true` | Có HTTPS; IP thật lấy từ `CF-Connecting-IP` để rate limit đúng người |
| `DEMO_MODE` | `true` đến hết bảo vệ | Dữ liệu nhà cung cấp là dữ liệu mẫu. Tắt khi có dữ liệu nhập tay đã kiểm chứng |
| `FX_POLL` | `true` | |
| `STATIC_DIR`, `FONT_DIR`, `CARD_CACHE_DIR` | `/opt/wischeck/static`, `/opt/wischeck/assets/fonts`, `/var/lib/wischeck/cards` | |
| `SMTP_*` | Free tier của Brevo hoặc Resend [CẦN XÁC NHẬN hạn mức] | Gửi OTP và cảnh báo. Cần xác minh tên miền gửi (SPF/DKIM) |
| `GOOGLE_CLIENT_ID/SECRET` | Tạo trên Google Cloud Console | Redirect URI: `https://wischeck.<ten-mien>/dang-nhap/google/callback` |
| `TELEGRAM_BOT_TOKEN/USERNAME`, `TELEGRAM_WEBHOOK_SECRET` | Tạo bot bằng BotFather | Có HTTPS thì dùng webhook `/api/v1/webhooks/telegram` thay cho long polling |

## 5. Các bước thực hiện

### Giai đoạn 0. Chốt quyết định (1 buổi)
- [ ] Chọn nguồn VM (mục 3) và đăng ký.
- [ ] Chọn tên miền. Chuyển DNS về Cloudflare.
- [ ] GVHD trả lời câu hỏi số 3 trong Kế hoạch đồ án: bản công khai được dùng tên thật của nhà cung cấp hay phải ẩn danh.

### Giai đoạn 1. Chuẩn bị trong repo (xong 22/12/2026; sổ tay thao tác: [deploy/README.md](../deploy/README.md))
- [x] `deploy/wischeck.service`: chạy bằng user `wischeck`, `Restart=on-failure`, `EnvironmentFile=/etc/wischeck/wischeck.env`, các tùy chọn khóa quyền của systemd (`ProtectSystem=strict`, chỉ ghi vào `StateDirectory=/var/lib/wischeck`).
- [x] Cloudflare Tunnel quản lý từ dashboard: cài bằng token (`cloudflared service install`), không cần file cấu hình ingress trên máy.
- [x] `deploy/backup.sh` (pg_dump định dạng custom, giữ 7 bản, rclone ra ngoài máy). Cách khôi phục ở mục 6 của sổ tay.
- [x] `deploy/install.sh`: tạo user và thư mục, chép file, cài cron sao lưu, đổi symlink `current`, khởi động lại, kiểm tra `/healthz`, tự quay lại bản trước nếu lỗi.
- [x] `deploy/setup-server.sh`: chuẩn bị máy mới (thay cho Giai đoạn 2 làm tay).
- [x] `deploy/wischeck-admin`: chạy `seed`, `make-admin`… với cấu hình production.
- [x] `Dockerfile` (multi-stage) và `docker-compose.yml` (app + Postgres 16): bản demo dự phòng trên laptop (rủi ro R3).
- [x] Workflow `release.yml`: đẩy tag `v*` thì chạy test, build release `x86_64` trên Ubuntu 24.04, đóng gói, đính vào GitHub Release.
- [x] Đưa repo lên GitHub (repo private) để workflow chạy được; bản `v0.1.0` build thành công.

> **Tiến độ (22/12/2026):** VM Azure `40.81.24.176` (East Asia, B2ats_v2) đã chạy `setup-server.sh`. Bản `v0.1.0` đã cài: dịch vụ chạy, dữ liệu mẫu và 89 ngày tỷ giá đã nạp, admin đã cấp, sao lưu chạy thử được. Tên miền `wischeck.tech` (Namify, miễn phí 1 năm qua Student Pack) đã đưa về Cloudflare; tunnel `wischeck-prod` chạy trên VM; **https://wischeck.tech** hoạt động. Từ bản `v0.2.1` chạy `DEMO_MODE=false`: chỉ dữ liệu thật từ nguồn miễn phí (Wise API, tỷ giá Vietcombank, tỷ giá thị trường).

### Giai đoạn 2. Dựng máy (nửa ngày)
- [ ] Cập nhật hệ điều hành, tạo user quản trị dùng khóa SSH, tắt đăng nhập SSH bằng mật khẩu, bật `ufw` (chỉ mở 22), bật `unattended-upgrades`, thêm 1 GB swap.
- [ ] Cài PostgreSQL 16 (chỉ nghe `localhost`), tạo DB `wischeck` và user riêng có mật khẩu.
- [ ] Cài `cloudflared`, tạo **named tunnel** gắn DNS `wischeck.<ten-mien>`, cài thành dịch vụ systemd.

### Giai đoạn 3. Đưa ứng dụng lên (nửa ngày)
- [ ] Tải gói từ GitHub Release, chạy `install.sh`, điền `/etc/wischeck/wischeck.env`.
- [ ] Chạy lần đầu:
  - `wischeck seed`: tạo dữ liệu mẫu, kéo tỷ giá và 90 ngày lịch sử.
  - `wischeck make-admin <email>`.
- [ ] Kiểm tra sau deploy (smoke test): `/healthz`, trang chủ có kết quả so sánh, ảnh phiếu PNG, đăng nhập OTP qua email thật, `/admin`, gửi thử một cảnh báo Telegram.
- [ ] Đăng ký Google OAuth và webhook Telegram với URL chính thức.

### Giai đoạn 4. Vận hành
- [ ] **Sao lưu:**
  - Cron 02:00 chạy `backup.sh`, rồi `rclone` đẩy bản sao ra ngoài máy (Google Drive của nhóm, hoặc Cloudflare R2 bản miễn phí [CẦN XÁC NHẬN]).
  - Thử khôi phục vào một DB tạm, ghi lại thời gian khôi phục vào báo cáo.
- [ ] **Giám sát:**
  - Một dịch vụ uptime miễn phí gọi `/healthz` mỗi 5 phút và báo qua email hoặc Telegram.
  - Xem log bằng `journalctl -u wischeck`, giới hạn dung lượng journald.
- [ ] **Cập nhật phiên bản:** đẩy tag, workflow build gói, rồi trên VM chạy `install.sh <phiên bản>`.
- [ ] **Quay lui:**
  - Giữ thư mục của phiên bản trước; đổi lại symlink `/opt/wischeck/current` và khởi động lại dịch vụ.
  - Migration CSDL chỉ được thêm, không sửa hay xóa, để quay lui không cần khôi phục dữ liệu.

### Giai đoạn 5. Trước buổi bảo vệ (tuần 15–16)
- [ ] Đóng băng tính năng. Gắn tag `v1.0.0` và deploy bản này.
- [ ] Sao lưu thủ công và tải bản sao về laptop.
- [ ] Chạy `docker compose up` trên laptop với dữ liệu demo để có bản dự phòng.
- [ ] Quay sẵn video demo. Chạy thử kịch bản demo (nút trong `/admin`) trên bản production.
- [ ] Đo hiệu năng, ghi số liệu vào chương "Đánh giá": thời gian phản hồi của trang so sánh, mức dùng RAM và CPU.

## 6. Lịch gắn với kế hoạch 16 tuần

| Tuần | Việc |
|---|---|
| 7 | Giai đoạn 0–1: chốt VM và tên miền, viết file `deploy/`, workflow release; thử toàn bộ trên máy lab |
| 8 | Giai đoạn 2–3: dựng VM, đưa P1 lên URL chính thức → **báo cáo giữa kỳ** |
| 9–14 | Mỗi đợt tính năng P2/P3 xong: gắn tag rồi deploy. Bật SMTP, OAuth, Telegram khi làm đến tính năng tương ứng |
| 15–16 | Giai đoạn 5 |

## 7. Rủi ro riêng của việc triển khai

| Rủi ro | Cách xử lý |
|---|---|
| Không đăng ký được VM miễn phí (cần thẻ, vùng hết máy) | Dùng credit Student Pack; nếu không được nữa thì thuê VPS trong nước khoảng 50–100.000đ/tháng; trong lúc chờ, tạm dùng phương án A với named tunnel |
| VM 1 GB RAM không đủ để biên dịch Rust | Không build trên VM: build trên GitHub Actions và chỉ chép binary lên |
| Mất dữ liệu | Sao lưu hằng ngày ra ngoài máy, đã thử khôi phục |
| Lộ bí mật (token bot, mật khẩu SMTP) | File môi trường quyền `640`; không commit; đổi ngay nếu lộ |
| Bị dội request | Rate limit theo IP của ứng dụng (NFR-13) cộng lớp chống DDoS cơ bản của Cloudflare |
| Nguồn tỷ giá miễn phí ngừng hoạt động | Đã có nguồn dự phòng (currency-api). Nhãn "dữ liệu cũ" và cơ chế ẩn phí ẩn khi tỷ giá tham chiếu quá 36 giờ (BR-05) |
