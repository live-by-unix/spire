# macOS

## Integration

- **Service**: LaunchDaemon `com.spire.service` running `spire-service` as
  root (required for `networksetup -setdnsservers`).
- **DNS control**: `networksetup -listallnetworkservices` enumerates active
  services (e.g. `Wi-Fi`, `USB 10/100/1000 LAN`); Spire captures each
  service's DNS servers, then sets `127.0.0.1`. Restore writes the captured
  values back, or `empty` (DHCP) where that was the original state.
- **State**: `/Library/Application Support/Spire/dns_state.json` (atomic
  writes) + `spire.db` + `api_token` (0640, group `admin` where possible).

## Permissions

- Installing the LaunchDaemon requires admin rights (the installer handles
  this).
- No Network Extension entitlement is used or claimed — Spire is a userspace
  DNS proxy, not a content filter.

## Code signing & notarization

CI supports optional signing via secrets (see docs/RELEASES.md). Unsigned
builds still work but Gatekeeper will warn on first launch
(`xattr -d com.apple.quarantine` or right-click → Open).

## Apple Silicon & Intel

Universal or per-arch DMGs/PKGs are built by CI for `aarch64-apple-darwin`
and `x86_64-apple-darwin`.

## Troubleshooting

- "Spire service is not running": `sudo launchctl kickstart -k system/com.spire.service`
- DNS broken after crash: the daemon restores DNS on SIGTERM; if the machine
  lost power, rerun the app and toggle protection off/on, or restore manually
  with `networksetup -setdnsservers <service> empty`.
