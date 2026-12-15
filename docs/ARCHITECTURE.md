# Architecture

## Components

```
┌─────────────────────────────────────────────────────────────┐
│                     spire-service (daemon)                  │
│                                                             │
│  ┌──────────┐   ┌────────────┐   ┌───────────────────────┐  │
│  │ spire-dns│   │  spire-api │   │   maintenance loop    │  │
│  │ UDP/TCP  │   │ axum :47821│   │ list updates, pruning │  │
│  │ filter   │   │ loopback   │   └───────────────────────┘  │
│  └────┬─────┘   └─────┬──────┘                              │
│       │               │                                     │
│  ┌────┴───────────────┴──────┐   ┌───────────────────────┐  │
│  │      spire-storage        │   │   spire-platform      │  │
│  │ SQLite (lists/rules/      │   │ DNS capture/apply/    │  │
│  │ activity/bypasses/settings│   │ restore per OS        │  │
│  └───────────────────────────┘   └───────────────────────┘  │
└─────────────────────────────────────────────────────────────┘
        ▲                    ▲                    ▲
   system DNS          desktop app (Tauri)   browser extensions
   127.0.0.1:53        authenticated API     authenticated API
```

## Crates

| Crate | Role |
|---|---|
| `spire-core` | Shared types: rules, lists, settings, domain normalization (IDNA, Punycode), errors. |
| `spire-rules` | Rule parsing + indexed matcher. Suffix-enumeration lookups; specificity-based precedence. |
| `spire-lists` | `.spirelist` format, hosts-file parsing, merge/dedupe, remote fetch + hash checks. |
| `spire-storage` | rusqlite/SQLite: lists, rules, activity, bypasses, settings, pairing codes. WAL mode. |
| `spire-dns` | DNS server: UDP+TCP, cache, upstream forwarding (plain/DoH/DoT), block strategies. |
| `spire-api` | axum HTTP API on 127.0.0.1, bearer auth, all UI/extension endpoints. |
| `spire-platform` | Per-OS DNS capture/apply/restore (`networksetup`, `netsh`, `resolvectl`). |
| `spire-service` | Daemon binary: wires everything, seeds built-in lists, runs maintenance. |

## Data flow — a DNS query

1. OS resolver sends query to `127.0.0.1:53` (UDP or TCP).
2. `spire-dns` parses the message, normalizes the qname.
3. If protection is off → forward upstream.
4. If a bypass matches → forward upstream (logged as allowed).
5. Rule snapshot evaluates the domain:
   - **Block** → synthetic response per `block_strategy`
     (NXDOMAIN / NODATA / sinkhole A/AAAA). Never forwarded upstream.
   - **Allow** → cache lookup, then upstream forward; response cached by TTL.
6. Activity event recorded (unless logging disabled) with rule + list info.

## Local API security

- Binds `127.0.0.1` only — unreachable from the LAN.
- `Authorization: Bearer <token>` required on all routes except `/v1/health`
  and `/v1/pair`.
- UI token: random, stored in `<data_dir>/api_token` mode 0600 (0640 admin
  group where possible).
- Extension token: issued by `/v1/pair` in exchange for a single-use,
  5-minute pairing code; stored as a SHA-256 hash.
- Input validation on all endpoints; import size limits; atomic state writes.

## Failure safety

- Original DNS config is captured **before** applying Spire DNS and stored in
  `dns_state.json` (atomic write).
- On disable/shutdown/uninstall, captured values are restored; if nothing was
  captured, interfaces are reset to DHCP where supported.
- Interfaces already pointing at a local resolver (127.x) are never
  overwritten — protects against clobbering dnsmasq/other filters.
