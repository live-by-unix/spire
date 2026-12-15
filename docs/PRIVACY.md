# Privacy

Spire is local-first. This document states exactly what leaves your machine.

## What stays local

- All configuration, lists, rules, settings → local SQLite (`spire.db`).
- Activity log (queried domains, action taken, matching rule/list) → local
  SQLite, with user-configurable retention or disabled entirely.
- The API token and extension tokens → local files/db only.
- No account, no sign-in, no device fingerprinting.

## What leaves your machine

- **DNS queries you allow** are forwarded to your chosen upstream resolver
  (Cloudflare/Google/Quad9/custom). That resolver sees the domains — this is
  inherent to DNS. DoH/DoT encrypt the path *to* the resolver but do not make
  lookups anonymous.
- **List updates**: if you enable auto-update or click "Update", Spire makes
  an HTTPS request to the list's `source_url`. No other telemetry exists.
- **Nothing else.** There is no analytics, crash reporting, or update
  phone-home in the app itself.

## Browser extensions

Talk only to `127.0.0.1:47821`. They store the extension token in local
extension storage. They send no data anywhere else.

## Honest limits

- DNS leaks: apps using hardcoded DoH (e.g. browser "Secure DNS") bypass
  Spire entirely — that's a feature of those apps, not a Spire leak.
- Your ISP/network sees traffic *to* the resolver unless you use DoH/DoT
  upstreams.
