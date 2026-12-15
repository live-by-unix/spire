#!/usr/bin/env bash
# Remove the Spire service on Linux and restore captured DNS settings.
set -euo pipefail

systemctl disable --now spire.service 2>/dev/null || true
rm -f /etc/systemd/system/spire.service /usr/local/bin/spire-service
systemctl daemon-reload

# Attempt DNS restore from captured state if the binary still exists elsewhere.
if command -v spire-service >/dev/null 2>&1; then
  spire-service --restore-dns || true
fi
echo "Spire service removed."
