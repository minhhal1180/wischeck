# Triển khai Wischeck lên máy chủ (Azure VM + Cloudflare Tunnel)

Sổ tay thao tác đi kèm [docs/06-ke-hoach-trien-khai.md](../docs/06-ke-hoach-trien-khai.md).
Máy đích: Ubuntu Server 24.04 LTS x64, 1 vCPU / 1 GiB (Azure Standard_B1s).

| File | Vai trò |
|---|---|
| `setup-server.sh` | Chuẩn bị máy mới một lần: cập nhật, swap, tường lửa, SSH chỉ dùng khóa, PostgreSQL, cloudflared |
| `install.sh` | Cài hoặc cập nhật một bản phát hành (`.tar.gz` từ GitHub Release); tự quay lại bản trước nếu lỗi |
| `wischeck.service` | Dịch vụ systemd, khóa quyền, chỉ ghi được vào `/var/lib/wischeck` |
| `wischeck.env.example` | Mẫu `/etc/wischeck/wischeck.env` |
| `wischeck-admin` | Chạy lệnh quản trị (`seed`, `make-admin`, `poll-fx`, `backfill`) với cấu hình production |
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
| Resource group | `wischeck-rg` (tạo mới) |
| Virtual machine name | `wischeck-prod` |
| Region | Southeast Asia |
| Image | Ubuntu Server 24.04 LTS – x64 Gen2 |
| Size | Standard_B1s (nhãn *free services eligible*) |
| Authentication | SSH public key · username `azureuser` · dán nội dung `wischeck_azure.pub` |
| Public inbound ports | Allow selected ports → chỉ **SSH (22)** |
| OS disk | Standard SSD |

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
3. Thêm **Public hostname**: chọn tên miền (ví dụ `wischeck.<ten-mien>`), Service = `HTTP`, URL = `127.0.0.1:8080`.

Máy chủ không mở cổng web nào. cloudflared tự kết nối ra Cloudflare.

## 4. Cài ứng dụng

```bash
sudo ./wischeck-v*-x86_64-linux/deploy/install.sh wischeck-v*-x86_64-linux.tar.gz
```

Lần đầu, script tạo `/etc/wischeck/wischeck.env` từ mẫu rồi dừng. Sửa file đó (ít nhất `PUBLIC_BASE_URL`), rồi:

```bash
sudo nano /etc/wischeck/wischeck.env
sudo systemctl enable --now wischeck
wischeck-admin seed                    # dữ liệu mẫu + tỷ giá thật + 90 ngày lịch sử
wischeck-admin make-admin <email>      # cấp quyền quản trị
curl -s http://127.0.0.1:8080/healthz  # → ok
```

Chưa cấu hình SMTP thì mã OTP đăng nhập nằm trong log: `journalctl -u wischeck | grep "mã OTP" | tail -1`.

Kiểm tra sau deploy:
- [ ] `https://<tên miền>/` hiện kết quả so sánh.
- [ ] Ảnh phiếu PNG tải được.
- [ ] Đăng nhập bằng OTP, vào được `/admin`.
- [ ] Đăng ký Google OAuth và webhook Telegram với URL chính thức (nếu dùng).

## 5. Cập nhật phiên bản

1. Trên máy dev: gắn tag và đẩy lên, ví dụ `git tag v0.3.0 && git push origin v0.3.0`. Workflow `release.yml` build và đính gói vào GitHub Release.
2. Tải gói mới về, `scp` lên máy chủ như bước 2, rồi chạy `sudo <thư mục gói>/deploy/install.sh <gói>.tar.gz`.

Nếu `/healthz` không lên trong 30 giây, script tự quay lại bản trước và in log lỗi.

Quay lui thủ công:

```bash
ls -1t /opt/wischeck/releases/
sudo ln -sfn /opt/wischeck/releases/<bản cũ> /opt/wischeck/current && sudo systemctl restart wischeck
```

Migration CSDL chỉ được *thêm* (bảng, cột có giá trị mặc định), không sửa hay xóa. Nhờ vậy bản cũ vẫn chạy được trên CSDL mới.

## 6. Sao lưu và khôi phục

Cron chạy `wischeck-backup` lúc 02:00 hằng ngày, giữ 7 bản trong `/var/backups/wischeck`.

Đẩy bản sao ra ngoài máy:

```bash
sudo -u wischeck rclone config               # tạo remote, ví dụ "gdrive" (Google Drive của nhóm)
sudo nano /etc/cron.d/wischeck               # RCLONE_REMOTE=gdrive:wischeck-backup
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
| Kéo tỷ giá ngay | `wischeck-admin poll-fx` |
| Dung lượng | `df -h /`, `du -sh /var/backups/wischeck /var/lib/wischeck` |
