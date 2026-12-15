#!/usr/bin/env bash
# Install the Spire background service on Linux (systemd).
# Run as root: sudo ./scripts/install-service-linux.sh /path/to/spire-service
set -euo pipefail

BIN="${1:?usage: $0 /path/to/spire-service}"
DATA_DIR=/var/lib/spire
UNIT=/etc/systemd/system/spire.service

install -d -m 0755 "$DATA_DIR"
install -m 0755 "$BIN" /usr/local/bin/spire-service

cat > "$UNIT" <<EOF
[Unit]
Description=Spire DNS protection service
After=network-online.target
Wants=network-online.target

[Service]
Type=simple
ExecStart=/usr/local/bin/spire-service
Environment=SPIRE_DATA_DIR=$DATA_DIR
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
EOF

systemctl daemon-reload
systemctl enable --now spire.service
echo "Spire service installed and started."
