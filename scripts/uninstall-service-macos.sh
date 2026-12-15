#!/usr/bin/env bash
# Remove the Spire LaunchDaemon on macOS.
set -euo pipefail

LABEL=com.spire.service
PLIST=/Library/LaunchDaemons/$LABEL.plist
launchctl bootout system/$LABEL 2>/dev/null || true
rm -f "$PLIST" /usr/local/bin/spire-service
echo "Spire service removed."
