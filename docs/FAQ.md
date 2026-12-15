# FAQ

**Does Spire slow down my internet?**
No meaningful impact. The rule matcher uses suffix-indexed hash lookups
(O(labels) per query); upstream latency dominates. A small TTL cache absorbs
repeat queries.

**Does Spire work if I close the window?**
Yes — the `spire-service` daemon is independent. Closing/hiding the UI never
stops protection; only toggling protection off or uninstalling does.

**Can Spire block a site on HTTPS?**
Yes at the DNS layer: the domain won't resolve, so the browser can't connect.
The branded "Spire Protected You" page requires the companion browser
extension — DNS alone cannot produce a valid HTTPS page, and Spire does not
intercept TLS.

**Does Spire see my browsing?**
It sees DNS queries (domains), which is inherent to DNS filtering. It stores
them locally per your retention settings and sends nothing to a Spire cloud —
there isn't one. See PRIVACY.md.

**Will Spire break DNS if it crashes?**
The service restores your original DNS on graceful shutdown. After a hard
crash, toggle protection off/on or restart the service; your captured config
is preserved in `dns_state.json`.

**Can I use my own DNS / DoH / DoT?**
Yes — Settings → DNS upstream supports plain IPs, custom DoH URLs, and DoT
hosts, ordered by priority.

**Does it support per-app or per-user rules?**
No — Spire is system-wide DNS filtering. Per-app control is out of scope.

**Linux without systemd-resolved?**
Spire's Linux backend targets systemd-resolved. NetworkManager-only setups
need manual DNS configuration or a local forwarder — documented limitation.
