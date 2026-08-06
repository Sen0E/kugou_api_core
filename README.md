# kugou-api Rust rewrite

This repository is the in-progress Rust library rewrite described in
[`RUST_REWRITE_DEVELOPMENT_GUIDE.md`](RUST_REWRITE_DEVELOPMENT_GUIDE.md).
The JavaScript project under ` 参考/` is a pinned, read-only compatibility
reference and is not part of the shipped library.

## Workspace

- `crates/kugou-api`: platform-independent protocol and business core
- `crates/kugou-ffi`: stable C ABI boundary
- `crates/xtask`: repository automation

## Development

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo xtask inventory
```

The endpoint inventory is generated at `docs/endpoint-inventory.md`. Its
automatically detected metadata starts as `unreviewed`; it does not represent a
claim that an endpoint has been implemented or parity-tested.

Protocol compatibility fixtures are generated from the pinned JavaScript
implementation without network access:

```sh
cd " 参考/KuGouMusicApi-1.6.0" && npm install --ignore-scripts --no-package-lock
cd ../.. && node tests/parity/generate_protocol_fixtures.js --write
```

The resulting sanitized fixture is checked into `tests/fixtures/protocol.json`;
normal Rust tests never require Node.js or network access.

