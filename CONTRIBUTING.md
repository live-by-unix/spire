# Contributing to Spire

Thanks for your interest. Spire is a security-sensitive application — please
read this before submitting changes.

## Ground rules

- **No fake functionality.** Every feature must actually work. No placeholder
  buttons, TODO stubs presented as features, mock statistics, or simulated
  protection.
- **No silent TLS interception.** Spire must never install root CAs or MITM
  traffic. The branded block page is delivered by browser extensions only.
- **DNS safety first.** Any change to DNS capture/apply/restore logic must
  preserve the invariant: *Spire never leaves a machine without working DNS.*
- **Privacy.** No telemetry, no analytics, no phone-home. Activity data stays
  local and user-controlled.

## Development setup

See [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md). In short:

```sh
pnpm install
cargo build --workspace
SPIRE_DATA_DIR=/tmp/spire-dev cargo run -p spire-service
pnpm --filter @spire/desktop tauri dev
```

## Testing

- Rust: `cargo test --workspace`
- Frontend: `pnpm --filter @spire/desktop test`
- Integration tests live in `tests/` and must never mutate real network
  configuration — use `SPIRE_DATA_DIR` and mock upstreams.

## Code style

- `cargo fmt` and `cargo clippy -- -D warnings` must pass.
- TypeScript: strict mode, no `any` leaks into public APIs.
- Keep commits focused; write clear messages.

## Security issues

Do **not** open public issues for vulnerabilities. See [SECURITY.md](SECURITY.md).
