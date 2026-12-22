#!/usr/bin/env bash
# Chuẩn bị máy chủ Ubuntu 24.04 mới cho Wischeck (chạy một lần, chạy lại cũng an toàn).
#   sudo ./setup-server.sh
# Làm: cập nhật hệ thống, tự cập nhật bảo mật, swap 1 GB, tường lửa (chỉ SSH), tắt đăng nhập
# SSH bằng mật khẩu, giới hạn log, PostgreSQL + CSDL wischeck, cài cloudflared.
# Không làm: tạo tunnel (cần token từ Cloudflare, xem deploy/README.md).
set -euo pipefail
[ "$(id -u)" -eq 0 ] || { echo "chạy bằng sudo" >&2; exit 1; }
export DEBIAN_FRONTEND=noninteractive NEEDRESTART_MODE=a

echo "== Gói hệ thống"
apt-get update -q
apt-get upgrade -yq
apt-get install -yq curl ca-certificates gnupg ufw unattended-upgrades postgresql rclone
dpkg-reconfigure -f noninteractive unattended-upgrades

echo "== Swap 1 GB"
if ! swapon --show | grep -q .; then
  fallocate -l 1G /swapfile
  chmod 600 /swapfile
  mkswap /swapfile >/dev/null
  swapon /swapfile
  grep -q '^/swapfile' /etc/fstab || echo '/swapfile none swap sw 0 0' >> /etc/fstab
fi

echo "== Tường lửa: chỉ mở SSH"
ufw allow OpenSSH >/dev/null
ufw --force enable >/dev/null

echo "== SSH: chỉ đăng nhập bằng khóa (file 01- được đọc trước nên thắng cấu hình mặc định của cloud image)"
cat > /etc/ssh/sshd_config.d/01-wischeck.conf <<'CONF'
PasswordAuthentication no
KbdInteractiveAuthentication no
PermitRootLogin no
CONF
sshd -t && systemctl reload ssh

echo "== Giới hạn log journald 200 MB"
mkdir -p /etc/systemd/journald.conf.d
printf '[Journal]\nSystemMaxUse=200M\n' > /etc/systemd/journald.conf.d/wischeck.conf
systemctl restart systemd-journald

echo "== PostgreSQL: user và CSDL wischeck (xác thực peer qua unix socket)"
id wischeck >/dev/null 2>&1 || useradd --system --home-dir /var/lib/wischeck --shell /usr/sbin/nologin wischeck
systemctl enable --now postgresql
sudo -u postgres psql -tAc "select 1 from pg_roles where rolname='wischeck'" | grep -q 1 \
  || sudo -u postgres createuser wischeck
sudo -u postgres psql -tAc "select 1 from pg_database where datname='wischeck'" | grep -q 1 \
  || sudo -u postgres createdb -O wischeck wischeck

echo "== cloudflared (kho apt chính thức của Cloudflare)"
if ! command -v cloudflared >/dev/null; then
  install -d -m 0755 /usr/share/keyrings
  curl -fsSL https://pkg.cloudflare.com/cloudflare-main.gpg -o /usr/share/keyrings/cloudflare-main.gpg
  echo 'deb [signed-by=/usr/share/keyrings/cloudflare-main.gpg] https://pkg.cloudflare.com/cloudflared any main' \
    > /etc/apt/sources.list.d/cloudflared.list
  apt-get update -q
  apt-get install -yq cloudflared
fi

echo
echo "Xong. PostgreSQL $(sudo -u postgres psql -tAc 'show server_version'), $(cloudflared --version | head -1)."
echo "Tiếp theo: sudo cloudflared service install <TOKEN>, rồi sudo ./install.sh <gói>.tar.gz"
