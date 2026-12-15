# Security Policy

## Reporting a vulnerability

Please report security vulnerabilities privately to the repository owner
(`live-by-unix`) via GitHub's private vulnerability reporting on this
repository, or by opening a draft security advisory. Do not disclose details
publicly until a fix is released.

## Scope

Spire handles DNS traffic and local system configuration, so the important
surfaces are:

- The local API (`127.0.0.1:47821`) — token authentication, loopback binding.
- DNS packet handling — malformed packets must not crash or hang the resolver.
- `.spirelist` / hosts-file import — size limits, format validation.
- DNS capture/restore — must never strand a machine without DNS.
- Browser-extension pairing — single-use, short-lived codes.

## Design commitments

- The API binds to loopback only and requires a bearer token.
- The API token is stored in the Spire data directory with owner-only
  permissions (mode 0600/0640).
- No telemetry, analytics, or cloud backend exists to compromise.
- Spire performs no TLS interception and installs no root certificates.
- Dependencies are pinned and audited in CI (`cargo audit`, `pnpm audit`).

## Supported versions

Only the latest release receives security fixes.
