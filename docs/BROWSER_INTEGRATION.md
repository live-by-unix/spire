# Browser Integration — "Spire Protected You"

## The HTTPS reality

DNS filtering cannot show a custom page on an HTTPS site: the browser expects
a valid TLS certificate for the real domain, and Spire does not (and will not)
install a root CA or intercept TLS. On a blocked HTTPS site without an
extension, the browser shows its normal "site can't be reached" error — that
is the honest, secure behavior.

The branded experience comes from **companion browser extensions**.

## How it works

1. The extension watches main-frame navigations (`webNavigation` /
   `tabs.onUpdated`).
2. For each http(s) URL it asks the local Spire API
   `GET /v1/check?host=…` (authenticated with the extension token).
3. If blocked, the tab is redirected to the extension's `blocked.html` page,
   which fetches `GET /v1/blockinfo?host=…` for rule/list/timestamp details.
4. The page offers:
   - **Continue to site (unsafe)** — deliberate one-click navigation to the
     original URL.
   - **Bypass for 5 minutes** — creates a temporary Spire bypass, then
     continues.
   - **Always allow this domain** — creates an `allow` rule, then continues.

If the Spire service is unreachable or the extension isn't paired, the
extension does nothing — it fails open (no blocking), because DNS filtering
is the actual enforcement layer.

## Pairing

Spire → Settings → Browser integration → **Generate pairing code**. Enter the
code in the extension's options page. The code is single-use and expires in
5 minutes; the issued token is stored (hashed) by the service.

## Compatibility

| Browser | Status |
|---|---|
| Chrome / Edge / Brave / Arc / Vivaldi (MV3) | `browser/chromium` |
| Firefox 121+ (MV3) | `browser/firefox` |
| Safari | Not supported (no WebExtension path shipped) |

Install by loading the unpacked extension (`chrome://extensions` → Developer
mode, or `about:debugging` in Firefox).

## Limitations

- The extension only improves UX for browsers it is installed in; DNS
  filtering applies system-wide regardless.
- WebSocket/QUIC traffic to blocked domains is still DNS-filtered.
- Hard-to-spot cases: DNS answers cached before a rule was added, DoH inside
  the browser bypassing system DNS (disable "Secure DNS" in browser settings
  for full coverage).
