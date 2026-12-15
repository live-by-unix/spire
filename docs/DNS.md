# DNS

## Listener

Spire's resolver listens on `127.0.0.1:<dns_port>` (default 53) for both UDP
and TCP. When protection is enabled, the OS resolver is pointed at this
address. The listener is loopback-only — other devices on the network cannot
use it.

## Upstream providers

Ordered failover list configured in Settings. Built-ins:

| Provider | Transport | Endpoint |
|---|---|---|
| Cloudflare | DoH | `https://cloudflare-dns.com/dns-query` |
| Cloudflare (plain) | UDP/TCP | `1.1.1.1` |
| Google | DoH | `https://dns.google/dns-query` |
| Google (plain) | UDP/TCP | `8.8.8.8` |
| Quad9 | DoH | `https://dns.quad9.net/dns-query` |
| Quad9 (plain) | UDP/TCP | `9.9.9.9` |
| Cloudflare DoT | TLS | `one.one.one.one:853` |

Custom providers support plain DNS (IP/host), DoH (URL), and DoT (host[:port]).
Queries try each provider in order with a configurable timeout
(default 4s); truncated UDP responses retry over TCP.

## Blocking behavior

Blocked queries are answered locally — they are **never** forwarded upstream.
The response strategy is configurable:

- **NXDOMAIN** (default): the name "does not exist".
- **NODATA**: NOERROR with zero answers.
- **Sinkhole**: NOERROR returning `0.0.0.0` (A) / `::` (AAAA), or a custom
  IPv4 for A queries.

Non-address query types (MX, TXT, …) get NXDOMAIN/NODATA per strategy.

## Caching

Successful upstream responses are cached keyed by (name, type, class) with
TTL = min(record TTL, configured cap, default 300s). Cache is in-memory,
bounded, and bypassed for blocked queries.

## DNSSEC — accurate limitations

- Spire does **not** perform DNSSEC validation itself.
- Upstreams with DNSSEC enabled (Cloudflare/Google/Quad9 defaults) return
  validated answers; the AD bit is preserved where the upstream sets it.
- Blocked names return unsigned synthetic responses. Stub resolvers that
  require DNSSEC will treat blocked names as bogus — this is intentional
  fail-closed behavior, but it means **DNSSEC-validating clients may show
  different errors** for blocked domains.
- Spire does not strip or forge DNSSEC records on forwarded answers.

## Privacy notes

- Your chosen upstream resolver sees every permitted query. DoH/DoT encrypt
  the transport to the resolver but do **not** anonymize you — the resolver
  still learns which domains you look up. For stronger privacy pair Spire
  with an upstream that publishes a no-log policy.
- Spire's local activity log stores queried domains on disk (configurable
  retention, can be disabled entirely).
