# Parity fixtures

`generate_protocol_fixtures.js` imports the pinned JavaScript implementation
and produces deterministic, sanitized vectors. It must not send HTTP requests
or contain real session data.

When protocol behavior changes:

1. regenerate `tests/fixtures/protocol.json`;
2. inspect the fixture diff;
3. run `cargo test --workspace --locked`;
4. explain intentional reference divergences in `docs/compatibility.md`.

