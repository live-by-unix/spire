# Rules

## Rule types

| Type | Example | Matches |
|---|---|---|
| `domain` | `example.com` | the domain **and all subdomains** |
| `host` | `ads.example.com` | exactly that host and its descendants (not sibling subdomains) |
| `wildcard` | `*.example.com` | proper subdomains of `example.com` at any depth |
| `tld` | `.xyz` or `.co.uk` | any hostname ending in that label suffix |

All matching is case-insensitive, strips trailing dots, and normalizes
internationalized names to Punycode (IDNA) before comparison.

## Precedence

When multiple rules match a query:

1. **Bypass entries** (temporary/persistent) always win — they short-circuit
   before rule evaluation.
2. **Specificity**: rules with more labels beat fewer-label rules, regardless
   of allow/block. `ads.example.com` beats `example.com`.
3. **Equal specificity**: `allow` beats `block` — this is how allowlist
   exceptions work.
4. **Remaining ties**: lower `priority` value wins; then the newest rule.

TLD rules score by their label count, so `.co.uk` is more specific than `.uk`
but less specific than any real domain rule.

## Notes

- There is deliberately **no regex rule type** — unsafe/ambiguous patterns are
  not a default feature.
- `host` vs `domain` differ only in intent/documentation; both match the
  named host and its descendants. `domain` additionally signals "this is the
  site itself" in the UI.
- TLD matching is label-suffix based, not strictly public-suffix based: `.uk`
  blocks all `.uk` names; `.co.uk` blocks only `*.co.uk`. Public-suffix
  metadata (eTLD+1) is used for display/grouping, not for matching.
