# Integration tests

Safe-mode tests that never touch real system DNS.

## Rust integration tests (run in CI)

```sh
cargo test --workspace
```

Covers: rule matching, list import/export/merge, SQLite operations,
activity retention, bypass lifecycle, and end-to-end DNS filtering
(UDP/TCP against a mock upstream on loopback).

## Manual end-to-end check (on a disposable VM)

```sh
# 1. Start the service with a scratch data dir.
SPIRE_DATA_DIR=/tmp/spire-e2e cargo run -p spire-service &

# 2. Enable protection via the API (requires the api_token file).
TOKEN=$(cat /tmp/spire-e2e/api_token)
curl -s -X POST http://127.0.0.1:47821/v1/protection \
  -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"enabled": true}'

# 3. Add a block rule and query DNS.
curl -s -X POST http://127.0.0.1:47821/v1/rules \
  -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"kind":"domain","value":"example.com","action":"block"}'
dig @127.0.0.1 bad.example.com   # expect NXDOMAIN
dig @127.0.0.1 example.org        # expect real answer

# 4. Disable protection — system DNS is restored.
curl -s -X POST http://127.0.0.1:47821/v1/protection \
  -H "Authorization: Bearer $TOKEN" -H 'content-type: application/json' \
  -d '{"enabled": false}'
```

Do **not** run step 2 on a machine whose DNS you cannot reconfigure —
enabling protection rewrites system DNS.
