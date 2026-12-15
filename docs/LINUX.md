# Linux

## Integration

- **Service**: systemd unit `spire.service` running `spire-service` as root.
- **DNS control**: prefers `resolvectl` (systemd-resolved):
  - capture: `resolvectl status` per-link DNS servers
  - apply: `resolvectl dns <link> 127.0.0.1`
  - restore: captured servers, or `resolvectl revert <link>` for DHCP links
- **State**: `/var/lib/spire/` — `spire.db`, `api_token`, `dns_state.json`.

## Supported distros

Best supported: systemd-resolved distros — Fedora, Ubuntu 22.04+ (with
resolved), Debian 12+, Arch, openSUSE.

NetworkManager-only systems (some spins without systemd-resolved): Spire's
resolvectl backend won't find links; use NetworkManager's DNS or run a
local dnsmasq in front. This is documented as a limitation rather than faked.

## Desktop packages

`.deb` and `.rpm` bundle the app + service unit; AppImage runs the UI
(portable) — install the service separately for full protection.

## Troubleshooting

- `systemctl status spire` — service state.
- `resolvectl status` — verify `127.0.0.1` DNS on links.
- Restore: `sudo resolvectl revert <link>` or `nmcli`/`dhclient` refresh.
