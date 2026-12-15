# Installation

## Prebuilt packages

Each GitHub release attaches installers built by CI:

| Platform | Artifacts |
|---|---|
| macOS Apple Silicon | `Spire_*_aarch64.dmg`, `*.pkg` |
| macOS Intel | `Spire_*_x64.dmg`, `*.pkg` |
| Windows x64 | `Spire_*_x64-setup.exe` (NSIS), `*.msi` |
| Windows ARM64 | `Spire_*_arm64-setup.exe` (where built) |
| Linux | `spire_*_amd64.deb`, `spire-*.x86_64.rpm`, `Spire-*.AppImage` |

Verify checksums (`SHA256SUMS`) before installing.

## What the installer does

- Installs the `spire-service` binary and registers it as a system service:
  - macOS: LaunchDaemon `com.spire.service`
  - Windows: service `Spire`
  - Linux: `spire.service` systemd unit
- Installs the desktop app.
- Does **not** change DNS until you enable protection in the app.

## First run

1. Launch **Spire**.
2. If prompted, allow the service to start (admin rights are required the
   first time on some platforms).
3. Dashboard → **Turn Protection On**. Spire snapshots your current DNS
   configuration, then points system DNS at `127.0.0.1`.
4. Enable the protection lists you want.

## Uninstalling

Use the platform uninstaller. It:

- Stops and removes the service.
- Restores your pre-Spire DNS configuration from `dns_state.json`.
- Removes application files.

If DNS is broken after uninstall, run the restore manually:

- macOS: `networksetup -setdnsservers Wi-Fi empty` (per service)
- Windows: `netsh interface ip set dns "Ethernet" dhcp`
- Linux: `sudo resolvectl revert <link>` or reconnect via NetworkManager.

See [TROUBLESHOOTING.md](TROUBLESHOOTING.md).
