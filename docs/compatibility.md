# Compatibility status

This document records verified behavior only. An item is not considered
compatible merely because it compiles.

## Protocol core

| Capability | Rust implementation | JS golden fixture | Status |
|---|---:|---:|---|
| MD5 / SHA-1 UTF-8 hashing | yes | yes | parity-tested |
| Android signature (standard/lite) | yes | yes | parity-tested |
| Web and register signatures | yes | yes | parity-tested |
| `signKey`, `signParams`, `signCloudKey`, `signParamsKey` | yes | yes | parity-tested |
| AES-128/192/256-CBC with PKCS#7 | yes | yes | parity-tested |
| Playlist AES derivation and base64 form | yes | yes | parity-tested |
| KRC XOR + zlib + UTF-8 decoding | yes | yes | parity-tested |
| MID MD5-to-decimal conversion | yes | yes | parity-tested |
| RSA raw / PKCS#1 v1.5 / OAEP-SHA256 | yes | yes | parity-tested |

The fixture includes Unicode, nested JSON with significant insertion order,
text request bodies, and raw binary request bodies. It contains no account,
device, or production service data.

## Endpoints

No network endpoint is claimed as supported yet. See
[`endpoint-inventory.md`](endpoint-inventory.md) for the migration inventory.
