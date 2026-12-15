# Troubleshooting

## "Spire service is not running"

- macOS: `sudo launchctl kickstart -k system/com.spire.service`
- Windows: `sc start Spire`
- Linux: `sudo systemctl start spire`

Then relaunch the app.

## No internet / DNS broken after enabling protection

1. Open Spire → turn Protection **Off** (restores captured DNS).
2. If still broken, restore manually:
   - macOS: `networksetup -listallnetworkservices`, then
     `networksetup -setdnsservers <service> empty`
   - Windows: `netsh interface ip set dns "<iface>" dhcp`
   - Linux: `sudo resolvectl revert <link>` (or reconnect)
3. Check the service log for upstream failures — try a different provider in
   Settings (e.g. plain DNS if DoH is blocked by the network).

## DNS broken after a crash/power loss

The service restores DNS on graceful shutdown (SIGTERM/systemd stop). After a
hard crash the OS may still point at `127.0.0.1`; restarting the service does
**not** re-capture (it detects existing Spire DNS and skips). Toggle
protection off→on in the app, or run the platform restore manually. If the
`dns_state.json` was captured, `spire-service` restore path reapplies it.

## Blocked site shows browser error, not Spire page

Expected without the extension — DNS can't serve a branded HTTPS page. Install
the companion extension (`browser/chromium` or `browser/firefox`) and pair it.

## Extension says "not paired" / API errors

- Generate a fresh pairing code in Spire → Settings → Browser integration
  (codes expire in 5 min, single use).
- Ensure `browser_integration_enabled` is on.
- Check the service is running and `api_token` is readable by the extension
  pairing flow.

## Lists not updating

- Check `source_url` is set (built-ins have maintained feeds).
- Corporate networks may block the feed host; import manually instead.
- Hash mismatch = the remote file changed format; re-import manually.

## High CPU / slow browsing

- Reduce cache TTL? No — increase cache TTL cap in Settings.
- Very large lists (500k+ rules) still match in ~µs via suffix indexing; if
  activity logging is heavy, reduce retention or disable it.
