#!/usr/bin/env bash
# Install the Spire LaunchDaemon on macOS.
# Run with sudo: sudo ./scripts/install-service-macos.sh /path/to/spire-service
set -euo pipefail

BIN="${1:?usage: $0 /path/to/spire-service}"
DATA_DIR="/Library/Application Support/Spire"
PLIST=/Library/LaunchDaemons/com.spire.service.plist
LABEL=com.spire.service

install -d -m 0755 "$DATA_DIR"
install -m 0755 "$BIN" /usr/local/bin/spire-service
# api_token should be readable by admin users for the UI.
chown -R root:admin "$DATA_DIR" 2>/dev/null || true
chmod 0750 "$DATA_DIR"

cat > "$PLIST" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>$LABEL</string>
  <key>ProgramArguments</key>
  <array>
    <string>/usr/local/bin/spire-service</string>
  </array>
  <key>EnvironmentVariables</key>
  <dict><key>SPIRE_DATA_DIR</key><string>$DATA_DIR</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>$DATA_DIR/service.log</string>
  <key>StandardErrorPath</key><string>$DATA_DIR/service.log</string>
</dict>
</plist>
EOF

chown root:wheel "$PLIST"
chmod 0644 "$PLIST"
launchctl bootout system/$LABEL 2>/dev/null || true
launchctl bootstrap system "$PLIST"
echo "Spire LaunchDaemon installed."
