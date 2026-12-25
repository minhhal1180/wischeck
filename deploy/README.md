# Triển khai Wischeck lên máy chủ (Azure VM + Cloudflare Tunnel)

Sổ tay thao tác đi kèm [docs/06-ke-hoach-trien-khai.md](../docs/06-ke-hoach-trien-khai.md).
Máy đích: Ubuntu Server 24.04 LTS x64, 1 GiB RAM trở lên (đang dùng Azure Standard_B2ats_v2, 2 vCPU / 1 GiB).

| File | Vai trò |
|---|---|
| `setup-server.sh` | Chuẩn bị máy mới một lần: cập nhật, swap, tường lửa, SSH chỉ dùng khóa, PostgreSQL, cloudflared |
| `install.sh` | Cài hoặc cập nhật một bản phát hành (`.tar.gz` từ GitHub Release); tự quay lại bản trước nếu lỗi |
| `wischeck.service` | Dịch vụ systemd, khóa quyền, chỉ ghi được vào `/var/lib/wischeck` |
| `wischeck.env.example` | Mẫu `/etc/wischeck/wischeck.env` |
| `wischeck-admin` | Chạy lệnh quản trị (`seed`, `make-admin`, `ingest`, `poll-fx`, `backfill`) với cấu hình production |
| `backup.sh` | Sao lưu CSDL hằng ngày, giữ 7 bản, đẩy ra ngoài máy bằng rclone (tùy chọn) |

Bố cục trên máy chủ:

```
/opt/wischeck/releases/<bản>/    binary + static/ + assets/ + deploy/
/opt/wischeck/current  →         bản đang chạy (symlink)
/etc/wischeck/wischeck.env       cấu hình (root:wischeck, 640)
/var/lib/wischeck/cards/         cache ảnh phiếu
/var/backups/wischeck/           bản sao lưu CSDL
```

## 1. Tạo VM trên Azure

Portal → **Create a resource → Virtual machine**:

| Mục | Giá trị |
|---|---|
| Resource group | `wischeck_group` (tạo mới) |
| Virtual machine name | `wischeck` |
| Region | East Asia |
| Image | Ubuntu Server 24.04 LTS – x64 Gen2 |
| Size | Standard_B2ats_v2 (2 vCPU, 1 GiB) |
| Authentication | SSH public key · username `azureuser` · dán nội dung `wischeck_azure.pub` |
| Public inbound ports | Allow selected ports → chỉ **SSH (22)** |
| OS disk | Standard SSD |

Gói Azure for Students chỉ cho tạo tài nguyên ở một số vùng. Lỗi `RequestDisallowedByAzure` nghĩa là vùng đang chọn không được phép; đổi sang vùng khác (với tài khoản của nhóm: Central India, East Asia, Indonesia Central, Japan West, Korea Central). Cỡ máy bị báo hết hạn mức thì chọn cỡ khác trong cùng nhóm B.

Trước khi bấm **Create**, xem giá ước tính ở bước **Review + create**. Sau khi tạo, vào **Cost Management → Budgets**, đặt cảnh báo khoảng 10 USD.

Kết nối thử từ Windows:

```powershell
ssh -i $HOME\.ssh\wischeck_azure azureuser@<IP>
```

## 2. Chuẩn bị máy (một lần)

Tải gói bản phát hành mới nhất (mục Releases của repo trên GitHub) về máy Windows, chép lên máy chủ:

```powershell
scp -i $HOME\.ssh\wischeck_azure wischeck-v*-x86_64-linux.tar.gz azureuser@<IP>:
```

Trên máy chủ, giải nén rồi chạy:

```bash
tar xzf wischeck-v*-x86_64-linux.tar.gz
sudo ./wischeck-v*-x86_64-linux/deploy/setup-server.sh
```

## 3. Tạo Cloudflare Tunnel

Cần tên miền đã ở trạng thái **Active** trên Cloudflare. Tên mục trên dashboard có thể khác đôi chút.

1. Cloudflare dashboard → **Zero Trust → Networks → Tunnels → Create a tunnel → Cloudflared**, đặt tên `wischeck-prod`.
2. Ở bước cài connector, chọn Debian. Chỉ chép phần **token** trong lệnh mẫu, rồi chạy trên máy chủ:
   ```bash
   sudo cloudflared service install <TOKEN>
   ```
3. Mở tunnel vừa tạo → tab **Routes → Add route → Published application**: chọn tên miền, Service = `HTTP`, URL = `127.0.0.1:8080`. Không chọn *Hostname routes* hay *Private*, vì hai loại đó chỉ dành cho mạng nội bộ. Trên dashboard cũ, mục này tên là **Public hostname**.
4. Vào tên miền → **SSL/TLS → Edge Certificates**, bật **Always Use HTTPS**. Không bật thì địa chỉ `http://` vẫn trả trang mà không chuyển sang HTTPS.

Token tunnel là bí mật: không gửi qua chat, không commit. Lộ thì tạo lại token trên dashboard rồi cài lại.

Máy chủ không mở cổng web nào. cloudflared tự kết nối ra Cloudflare.

## 4. Cài ứng dụng

```bash
sudo ./wischeck-v*-x86_64-linux/deploy/install.sh wischeck-v*-x86_64-linux.tar.gz
```

Lần đầu, script tạo `/etc/wischeck/wischeck.env` từ mẫu rồi dừng. Sửa file đó (ít nhất `PUBLIC_BASE_URL`), rồi:

```bash
sudo nano /etc/wischeck/wischeck.env
sudo systemctl enable --now wischeck
wischeck-admin seed                    # hành lang, ngày lễ, hướng dẫn + tỷ giá thật + 90 ngày lịch sử
wischeck-admin ingest                  # kéo ngay dữ liệu các hãng (sau đó dịch vụ tự kéo mỗi giờ)
wischeck-admin make-admin <email>      # cấp quyền quản trị
curl -s http://127.0.0.1:8080/healthz  # → ok
```

Với `DEMO_MODE=false`, lệnh `seed` không tạo nhà cung cấp mẫu; dữ liệu các hãng đến từ `ingest`.

Quản trị viên mở `/admin` để đăng nhập (web không có nút đăng nhập, `/dang-nhap` mở thẳng sẽ báo 404). Chưa cấu hình SMTP thì mã OTP đăng nhập nằm trong log: `journalctl -u wischeck | grep "mã OTP" | tail -1`.

Kiểm tra sau deploy:
- [ ] `https://<tên miền>/` hiện kết quả so sánh cho cả 3 hành lang.
- [ ] Ảnh phiếu PNG tải được.
- [ ] Đăng nhập bằng OTP, vào được `/admin`.
- [ ] Đăng ký Google OAuth và webhook Telegram với URL chính thức (chỉ khi bật `ACCOUNTS_ENABLED=true`).

## 5. Cập nhật phiên bản

1. Đẩy code lên `main`, chờ workflow **CI** đạt.
2. Gắn tag và đẩy lên, ví dụ `git tag v0.6.0 && git push origin v0.6.0`. Workflow **Release** build và đính gói cùng file `.sha256` vào GitHub Release (khoảng 7–8 phút).
3. Tải gói mới về, so `sha256`, `scp` lên máy chủ như bước 2, giải nén, rồi chạy `sudo <thư mục gói>/deploy/install.sh <gói>.tar.gz`.
4. Mở web, thử so sánh cả 3 hành lang.

Chỉ sửa tài liệu thì không cần gắn tag hay deploy.

Nếu `/healthz` không lên trong 30 giây, script tự quay lại bản trước và in log lỗi.

Quay lui thủ công:

```bash
ls -1t /opt/wischeck/releases/
sudo ln -sfn /opt/wischeck/releases/<bản cũ> /opt/wischeck/current && sudo systemctl restart wischeck
```

Migration CSDL chỉ được *thêm* (bảng, cột có giá trị mặc định), không sửa hay xóa. Nhờ vậy bản cũ vẫn chạy được trên CSDL mới.

## 6. Sao lưu và khôi phục

File `/etc/cron.d/wischeck` chạy `wischeck-backup` lúc 02:00 hằng ngày (giờ máy chủ, UTC), giữ 7 bản trong `/var/backups/wischeck`.

> **Lỗi đã biết (đến `v0.6.0`):** `install.sh` ghi dòng `RCLONE_REMOTE=` để trống. Cron trên Ubuntu coi đó là sai cú pháp và **bỏ qua cả file**, nên không có bản sao lưu nào được tạo. Sau khi cài, xóa dòng đó (hoặc điền giá trị thật):
>
> ```bash
> sudo sed -i '/^RCLONE_REMOTE=$/d' /etc/cron.d/wischeck
> sudo -u wischeck wischeck-backup                              # chạy thử, in ra đường dẫn bản sao
> sudo journalctl -u cron --since -5min | grep -i error          # không được có "bad minute"
> ```

Hôm sau kiểm tra lại: `sudo ls -lt /var/backups/wischeck` phải có bản mới lúc 02:00.

Đẩy bản sao ra ngoài máy:

```bash
sudo -u wischeck rclone config               # tạo remote, ví dụ "gdrive" (Google Drive của nhóm)
sudo nano /etc/cron.d/wischeck               # thêm dòng RCLONE_REMOTE=gdrive:wischeck-backup
sudo -u wischeck wischeck-backup             # chạy thử
```

Khôi phục trên máy chủ:

```bash
sudo systemctl stop wischeck
sudo -u postgres dropdb wischeck && sudo -u postgres createdb -O wischeck wischeck
sudo -u wischeck pg_restore --no-owner -d wischeck /var/backups/wischeck/wischeck-<thời điểm>.dump
sudo systemctl start wischeck
```

Thử khôi phục ít nhất một lần trước buổi bảo vệ, và ghi lại thời gian khôi phục.

## 7. Demo dự phòng trên laptop (Docker)

Chưa build thử lần nào; cần chạy thử trước buổi bảo vệ. Bản này bật `DEMO_MODE=true` (có Demo A–D và kịch bản demo).

```bash
docker compose up --build              # http://localhost:8080, tự tạo dữ liệu mẫu
```

Dùng dữ liệu production:

```bash
docker compose up -d db
docker compose exec -T db pg_restore -U wischeck -d wischeck --no-owner --clean --if-exists < wischeck-<thời điểm>.dump
docker compose up --build app
```

## 8. Lệnh hay dùng

| Việc | Lệnh |
|---|---|
| Trạng thái | `systemctl status wischeck cloudflared` |
| Log | `journalctl -u wischeck -f` |
| Khởi động lại | `sudo systemctl restart wischeck` |
| Kéo dữ liệu các hãng ngay | `wischeck-admin ingest` |
| Kéo tỷ giá thị trường ngay | `wischeck-admin poll-fx` |
| Bản đang chạy | `readlink /opt/wischeck/current` |
| Mã OTP khi chưa có SMTP | `journalctl -u wischeck \| grep "mã OTP" \| tail -1` |
| Dung lượng | `df -h /`, `du -sh /var/backups/wischeck /var/lib/wischeck` |
