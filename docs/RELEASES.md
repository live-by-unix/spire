# Releases

## Versioning

Semantic versioning. Tags are `vX.Y.Z`; releases are cut from `main` once CI
is green and the checklist below passes.

## CI pipeline (`.github/workflows/release.yml`)

- **rust.yml**: fmt, clippy, tests on macOS/Windows/Linux.
- **frontend.yml**: pnpm install, lint, vitest, vite build.
- **release.yml**: matrix builds per platform/arch → Tauri bundles +
  `spire-service` binaries + checksums → draft GitHub release.

## Artifacts per platform

- macOS: `.dmg` (aarch64, x86_64), `.pkg`
- Windows: NSIS `.exe`, WiX `.msi` (x64; arm64 when toolchain available)
- Linux: `.deb`, `.rpm`, `.AppImage`

## Signing & notarization (optional secrets)

| Secret | Purpose |
|---|---|
| `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY` | macOS code signing |
| `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID` | notarytool notarization |
| `WINDOWS_CERTIFICATE` (base64 pfx), `WINDOWS_CERT_PASSWORD` | Authenticode signing |

Without secrets, artifacts are unsigned — functional but Gatekeeper/SmartScreen
will warn. This is documented, not hidden.

## Release checklist

- [ ] `cargo fmt`, `clippy -D warnings`, `cargo test` green
- [ ] Frontend tests + production build green
- [ ] All platform artifacts built and checksums published
- [ ] Release notes drafted from CHANGELOG
- [ ] Known limitations documented
