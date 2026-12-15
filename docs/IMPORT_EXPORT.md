# Import & Export

## `.spirelist` format (v1)

Versioned JSON:

```json
{
  "format": "spirelist",
  "version": 1,
  "name": "My Protection List",
  "description": "optional",
  "author": "optional",
  "homepage": "optional",
  "license": "optional",
  "source_url": "optional — maintained upstream for updates",
  "rules": [
    { "type": "domain",   "value": "example.com",      "action": "block" },
    { "type": "host",     "value": "ads.example.com",  "action": "block" },
    { "type": "wildcard", "value": "*.ads.example.net","action": "block" },
    { "type": "tld",      "value": ".xyz",             "action": "block" },
    { "type": "domain",   "value": "trusted.example",  "action": "allow" }
  ]
}
```

`action` defaults to `block`. `type` is one of `domain`, `host`, `wildcard`,
`tld` (see RULES.md).

## Import options

- **Add as new list** — creates a list with a fresh id.
- **Merge into existing** — dedupes on (type, normalized value, action);
  existing rules keep their ids, new rules get fresh ids.
- **Replace existing** — incoming rules become the list's rules; list metadata
  is preserved.

The UI always offers a **preview** (name, rule count, errors, duplicates
skipped, sample rules) before applying. Malformed files are rejected; imports
are capped at 10 MiB / 500k rules.

## Hosts files

`0.0.0.0 bad.example.com` style files are auto-detected (non-JSON content) and
imported as `domain` block rules. Comments (`#`) and inline comments are
handled; each hostname line may list multiple domains.

## Export

Lists export as `.spirelist` JSON preserving metadata and all rules. Remote
(`source_url`) lists re-download and verify against the stored SHA-256 hash.

## Migration

`version` is checked on parse; files newer than the supported version are
rejected rather than silently mangled.
