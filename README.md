# Spire

**Your internet. Your rules.**

Spire is a lightweight, user-controlled DNS protection application for macOS,
Windows, and Linux. It lets you decide exactly which websites, domains,
subdomains, and domain extensions your computer can reach — with
customizable blocklists, custom rules, a local activity log, and transparent
control over your DNS resolution.

<p align="center">
  <img src="assets/logo.png" alt="Spire logo" width="160">
</p>

## What Spire is

- A local DNS resolver that sits between your system and your chosen upstream
  resolvers (Cloudflare, Google, Quad9, or any custom plain-DNS / DoH / DoT
  endpoint).
- A rule engine supporting exact domains, subdomains, wildcards, TLD/suffix
  blocking, and allowlist exceptions with defined precedence.
- A protection-list manager: create, edit, import, export, merge, and
  auto-update community lists.
- A desktop app (Tauri 2 + React) plus a persistent background service that
  keeps protecting you when the window is closed.
- Companion browser extensions (Chromium and Firefox) that show a branded
  **Spire Protected You** page when you hit a blocked site.

## What Spire is not

- **Not an antivirus.** Spire filters at the DNS/domain layer only. It cannot
  inspect page content, stop IP-literal traffic, or replace endpoint
  protection.
- **Not a TLS-intercepting filter.** Spire never installs a root certificate
  and never performs MITM inspection. Blocked HTTPS sites produce a normal
  browser error; the branded warning page comes from the optional browser
  extension.
- **Not a cloud service.** No account, no telemetry, no mandatory backend.
  Everything lives on your machine in a local SQLite database.

## How it works

```
App → system DNS (127.0.0.1) → spire-service (DNS engine)
                                  ├─ rule match? → block response (NXDOMAIN/NODATA/sinkhole)
                                  ├─ bypass?     → forward upstream
                                  └─ otherwise   → forward upstream (UDP/TCP/DoH/DoT, cached)
```

The desktop app and browser extensions talk to the service over an
authenticated loopback-only HTTP API (`127.0.0.1:47821`). See
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Install

Prebuilt installers are attached to each
[GitHub release](https://github.com/live-by-unix/spire/releases):

- **macOS**: DMG for Apple Silicon and Intel (PKG available in CI artifacts).
- **Windows**: MSI/EXE installers for x64 (ARM64 where built).
- **Linux**: `.deb`, `.rpm`, and AppImage.

The installer registers the `spire-service` background service and, on first
launch, the app lets you enable protection — which captures your current DNS
settings, points the system resolver at Spire, and restores them when you
disable protection or uninstall.

See [docs/INSTALLATION.md](docs/INSTALLATION.md) for details and
[TROUBLESHOOTING](docs/TROUBLESHOOTING.md) if DNS doesn't come back.

## Quick start

1. Install Spire and launch the app.
2. Dashboard → **Turn Protection On**.
3. Browse the Protection Lists section; enable the built-in lists you want.
4. (Optional) Install the matching browser extension from `browser/` for the
   branded block page, and pair it via Settings → Browser integration.

## Documentation

| Document | Contents |
|---|---|
| [INSTALLATION](docs/INSTALLATION.md) | Install / uninstall per platform |
| [DEVELOPMENT](docs/DEVELOPMENT.md) | Build from source |
| [ARCHITECTURE](docs/ARCHITECTURE.md) | System design |
| [DNS](docs/DNS.md) | Resolver behavior, upstreams, DNSSEC notes |
| [RULES](docs/RULES.md) | Rule syntax and precedence |
| [LISTS](docs/LISTS.md) | Protection lists and built-ins |
| [IMPORT_EXPORT](docs/IMPORT_EXPORT.md) | `.spirelist` format, hosts files |
| [BROWSER_INTEGRATION](docs/BROWSER_INTEGRATION.md) | Extensions and block pages |
| [MACOS](docs/MACOS.md) / [WINDOWS](docs/WINDOWS.md) / [LINUX](docs/LINUX.md) | Platform specifics |
| [PRIVACY](docs/PRIVACY.md) | Data handling |
| [SECURITY](SECURITY.md) | Security policy |
| [TROUBLESHOOTING](docs/TROUBLESHOOTING.md) | Common issues |
| [RELEASES](docs/RELEASES.md) | Release process |
| [FAQ](docs/FAQ.md) | Frequently asked questions |

## License

BSD-3-Clause — see [LICENSE](LICENSE).

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).
