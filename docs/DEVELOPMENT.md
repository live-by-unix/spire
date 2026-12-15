# Development

## Prerequisites

- Rust stable (1.85+), `cargo`
- Node.js 20+ and `pnpm` (`npm i -g pnpm` or corepack)
- Platform build deps for Tauri:
  - macOS: Xcode CLT
  - Windows: MSVC build tools, WebView2
  - Linux: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`

## Layout

```
crates/            Rust libraries (core, rules, lists, storage, dns, api, platform)
services/          spire-service background daemon
apps/desktop/      Tauri 2 + React frontend (src-tauri = Rust backend)
browser/           Chromium + Firefox extensions
lists/default/     Built-in .spirelist files
tests/             Cross-crate integration tests
```

## Build & run

```sh
pnpm install
cargo build --workspace

# Run the service against a scratch data dir (no system DNS changes):
SPIRE_DATA_DIR=/tmp/spire-dev cargo run -p spire-service

# Run the desktop app in dev mode:
pnpm --filter @spire/desktop tauri dev
```

The UI reads `api_token` from `$SPIRE_DATA_DIR` (or the platform data dir) and
calls `http://127.0.0.1:47821`.

## Safe testing

- Never run `spire-service` with protection enabled on a machine you can't
  afford to reconfigure DNS on. Use `SPIRE_DATA_DIR` and do **not** call
  `platform::enable` in tests.
- DNS integration tests use a mock upstream on loopback.
- `tests/` contains safe-mode integration scripts.

## Checks

```sh
cargo fmt --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
pnpm --filter @spire/desktop test
```
