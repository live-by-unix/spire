# Windows

## Integration

- **Service**: Windows service `Spire` (LocalSystem) running `spire-service`.
  Install/remove via `sc.exe` or the MSI/NSIS installer.
- **DNS control**: `netsh interface ip show dns` captures per-interface DNS;
  `netsh interface ip set dns <iface> static 127.0.0.1` applies Spire;
  restore sets captured statics or returns interfaces to DHCP.
- **State**: `C:\ProgramData\Spire\` — `spire.db`, `api_token`, `dns_state.json`.

## Permissions

- Service install and DNS changes require elevation; the service runs as
  LocalSystem so no per-command UAC prompts occur at runtime.
- The desktop app reads `api_token` from ProgramData; standard users may need
  the file ACL adjusted (installer sets appropriate read permissions).

## ARM64

`aarch64-pc-windows-msvc` builds are attempted in CI where the toolchain is
available; x64 is the primary target.

## Troubleshooting

- `sc query Spire` — service state.
- `sc stop Spire` then `sc start Spire` — restart.
- DNS broken: `netsh interface ip set dns "<iface>" dhcp` per interface, or
  toggle protection off in the app (restores captured config).
