# Changelog

All notable changes to Spire are documented here. Format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## [1.0.5]

### Added

- Activity page now shows an "Active bypasses" card listing every temporary/persistent bypass (created via the browser block page or manually) with per-bypass Revoke buttons and confirmation dialogs.

## [1.0.4]

### Fixed

- Browser extension block-page actions (Continue unsafe, Bypass 5 minutes, Always allow) now work in both Chromium and Firefox: replaced `chrome.tabs.update` (requires tabId in Firefox) with direct navigation, and stopped caching "blocked" verdicts so bypasses/allow rules take effect on the very next navigation without depending on cache-invalidation messages. Extension version 1.0.2.

## [1.0.3]

### Fixed

- Delete actions (lists, rules, activity history) now use an in-app confirmation dialog instead of the unsupported native `confirm()` dialog, which silently blocked deletions in the Tauri webview. Delete failures now surface error messages.

## [1.0.2]

### Added

- Spire logo now shown in the app sidebar; dedicated monochrome template icon for the macOS menu bar.

### Fixed

- Blocked page (browser extensions) now displays the Spire logo.

## [1.0.1]

### Fixed

- List import now detects `.spirelist` vs hosts-file format from content
  instead of relying on the filename, so pasted/imported hosts lists without a
  `.hosts` filename (and remote URL imports) parse correctly.

## [1.0.0] — Unreleased

### Added

- DNS filtering engine: UDP+TCP listener, plain/DoH/DoT upstreams, TTL cache,
  timeouts with multi-provider failover, graceful shutdown.
- Rule engine: domain, host, wildcard, and TLD/suffix rules; allow/block
  precedence by specificity; case/IDNA normalization; public-suffix-aware
  metadata.
- SQLite storage: lists, rules, activity, bypasses, settings, pairing codes.
- `.spirelist` v1 JSON format plus hosts-file import; preview, merge, replace,
  dedupe, and remote HTTPS updates with hash verification.
- Local authenticated API on `127.0.0.1` for UI and extensions.
- macOS (`networksetup` + LaunchDaemon), Windows (`netsh` + service), and
  Linux (`resolvectl` + systemd) DNS capture/apply/restore.
- Tauri 2 desktop app: Dashboard, Lists, Rules, Activity, Statistics,
  Settings, About; dark/light/system theme; system tray.
- Chromium (MV3) and Firefox browser extensions with the branded
  "Spire Protected You" block page, temporary bypass, and allowlist actions.
- Built-in starter lists: Essentials (DNS-rebinding protection), Malware,
  Tracker, Advertising — all editable/disableable.

### Security

- Loopback-only API with bearer-token auth; extension tokens issued via
  single-use pairing codes; token stored owner-only.
- Import size/rule-count limits; atomic DNS state writes.

### Known limitations

- Windows service packaging and ARM64 builds are produced by CI; manual
  verification on those platforms is pending hardware access.
- Linux support targets systemd-resolved distros; NetworkManager-only systems
  fall back to manual DNS configuration (documented).
