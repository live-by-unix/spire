# Protection Lists

Lists are named collections of rules — the primary way to manage protection at
scale.

## List metadata

Each list carries: name, description, author, version, homepage, license,
source URL, built-in/essential flags, enabled state, rule count, created /
updated / last-update-check timestamps, and a content hash for update
verification.

- **Built-in** lists ship with Spire and can be edited, disabled, or (except
  essentials) deleted.
- **Essential** lists (currently *Spire Essentials*) cannot be deleted — only
  disabled. They protect against DNS-rebinding wildcard services.

## Built-in lists

| List | Contents | Source |
|---|---|---|
| Spire Essentials | Wildcard-DNS/rebinding services (nip.io, sslip.io, …) | curated, essential |
| Spire Malware Protection | seed + URLhaus hostfile updates | abuse.ch URLhaus |
| Spire Tracker Protection | tracker domains seed | Disconnect simple_tracking |
| Spire Ad Blocking | major ad-network domains | curated seed |

These are **starter lists, not authoritative threat feeds**. Enable "Update
from source" (or set an update interval) to pull the maintained upstream
files; Spire verifies content over HTTPS and records a SHA-256 hash.

## Managing lists

In the desktop app: create, rename, edit, enable/disable, delete, view rules,
export, and merge imports. The API exposes the same operations for scripts.

Remote updates never touch user-created lists — only lists with a
`source_url` (built-ins and explicitly linked lists) are fetched, and the
fetched content replaces that list's rules wholesale (documented behavior for
tracked lists).
