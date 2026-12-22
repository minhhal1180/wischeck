#!/usr/bin/env bash
# Sao lưu CSDL (pg_dump định dạng custom), giữ $BACKUP_KEEP bản mới nhất.
# Cron chạy hằng ngày dưới user wischeck (xem /etc/cron.d/wischeck do install.sh tạo).
# Nếu đặt RCLONE_REMOTE (ví dụ "gdrive:wischeck-backup") và đã cấu hình rclone cho user wischeck,
# bản sao được đẩy ra ngoài máy.
set -euo pipefail
umask 077
DIR=${BACKUP_DIR:-/var/backups/wischeck}
KEEP=${BACKUP_KEEP:-7}
DB=${PGDATABASE:-wischeck}
ts=$(date -u +%Y%m%dT%H%M%SZ)
out="$DIR/wischeck-$ts.dump"
pg_dump -Fc --no-owner -d "$DB" -f "$out.part"
mv "$out.part" "$out"
ls -1t "$DIR"/wischeck-*.dump | tail -n +"$((KEEP + 1))" | xargs -r rm -f
if [ -n "${RCLONE_REMOTE:-}" ] && command -v rclone >/dev/null 2>&1; then
  rclone copy "$out" "$RCLONE_REMOTE"
fi
echo "$out"
