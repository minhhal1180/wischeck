#!/usr/bin/env bash
# Cài hoặc cập nhật một bản phát hành Wischeck trên máy chủ Ubuntu đã chạy setup-server.sh.
#   sudo ./install.sh wischeck-v1.0.0-x86_64-linux.tar.gz
# Bản mới nằm ở /opt/wischeck/releases/<tên>, /opt/wischeck/current trỏ tới bản đang chạy.
# Nếu /healthz không trả về "ok" trong 30 giây, tự quay lại bản trước.
set -euo pipefail

die() { echo "LỖI: $*" >&2; exit 1; }
[ "$(id -u)" -eq 0 ] || die "chạy bằng sudo"
TARBALL=${1:-}
[ -f "$TARBALL" ] || die "cú pháp: sudo $0 <file .tar.gz của bản phát hành>"

ROOT=/opt/wischeck
ENV_FILE=/etc/wischeck/wischeck.env
name=$(basename "$TARBALL" .tar.gz)
dest=$ROOT/releases/$name

id wischeck >/dev/null 2>&1 || useradd --system --home-dir /var/lib/wischeck --shell /usr/sbin/nologin wischeck

echo "== Giải nén $name"
mkdir -p "$ROOT/releases"
rm -rf "$dest.tmp"
mkdir "$dest.tmp"
tar xzf "$TARBALL" -C "$dest.tmp" --strip-components=1 --no-same-owner
[ -x "$dest.tmp/wischeck" ] || die "gói không có binary wischeck"
rm -rf "$dest"
mv "$dest.tmp" "$dest"

echo "== Cài file hệ thống"
install -d -m 750 -o root -g wischeck /etc/wischeck
install -m 644 "$dest/deploy/wischeck.service" /etc/systemd/system/wischeck.service
install -m 755 "$dest/deploy/wischeck-admin" /usr/local/bin/wischeck-admin
install -m 755 "$dest/deploy/backup.sh" /usr/local/sbin/wischeck-backup
install -d -m 750 -o wischeck -g wischeck /var/backups/wischeck
if [ ! -f /etc/cron.d/wischeck ]; then
  cat > /etc/cron.d/wischeck <<'CRON'
# Sao lưu CSDL Wischeck lúc 02:00 (giờ máy chủ).
# Muốn đẩy bản sao ra ngoài máy thì bỏ dấu # ở dòng dưới. Không để trống giá trị: cron sẽ bỏ qua cả file.
# RCLONE_REMOTE=gdrive:wischeck-backup
0 2 * * * wischeck /usr/local/sbin/wischeck-backup >/dev/null
CRON
  chmod 644 /etc/cron.d/wischeck
else
  # Bản cài đến v0.6.0 ghi "RCLONE_REMOTE=" trống, sai cú pháp cron nên sao lưu không bao giờ chạy.
  sed -i 's|^RCLONE_REMOTE=$|# RCLONE_REMOTE=gdrive:wischeck-backup|' /etc/cron.d/wischeck
fi

prev=$(readlink -f "$ROOT/current" 2>/dev/null || true)
ln -sfn "$dest" "$ROOT/current.new"
mv -T "$ROOT/current.new" "$ROOT/current"
systemctl daemon-reload

if [ ! -f "$ENV_FILE" ]; then
  install -m 640 -o root -g wischeck "$dest/deploy/wischeck.env.example" "$ENV_FILE"
  echo
  echo "Đã tạo $ENV_FILE từ mẫu. Sửa PUBLIC_BASE_URL (và SMTP/Google/Telegram nếu có), rồi:"
  echo "  sudo systemctl enable --now wischeck"
  echo "  wischeck-admin seed && wischeck-admin make-admin <email>"
  exit 0
fi

echo "== Khởi động lại dịch vụ"
systemctl enable wischeck >/dev/null 2>&1
systemctl restart wischeck

bind=$(sed -n 's/^BIND_ADDR=//p' "$ENV_FILE" | tr -d '"' | tail -1)
bind=${bind:-127.0.0.1:8080}
for _ in $(seq 1 30); do
  if [ "$(curl -fsS "http://$bind/healthz" 2>/dev/null)" = "ok" ]; then
    echo "OK: $name đang chạy ($bind)."
    # Giữ 3 bản gần nhất (không xóa bản đang chạy).
    ls -1dt "$ROOT"/releases/*/ | sed 's#/$##' | grep -vx "$dest" | tail -n +3 | xargs -r rm -rf
    exit 0
  fi
  sleep 1
done

echo "LỖI: /healthz không phản hồi. 30 dòng log cuối:" >&2
journalctl -u wischeck -n 30 --no-pager >&2 || true
if [ -n "$prev" ] && [ -d "$prev" ] && [ "$prev" != "$dest" ]; then
  echo "== Quay lại bản trước: $prev" >&2
  ln -sfn "$prev" "$ROOT/current.new"
  mv -T "$ROOT/current.new" "$ROOT/current"
  systemctl restart wischeck
fi
exit 1
