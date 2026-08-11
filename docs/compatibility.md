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

| Endpoint | Prepared request parity | Response handling | Live tested | Status |
|---|---:|---:|---:|---|
| `server_now` | standard + lite | JSON/errors/cookies | Linux | live-tested |
| `search` | anonymous Web search | raw JSON/errors + path access | Linux | live-tested |
| `lyric` | standard + lite | base64 LRC and KRC | no | parity-tested |
| `login_qr_key` | standard + lite Web signature | raw JSON/QR image | Linux | live-tested |
| `login_qr_check` | standard + lite Web signature | raw JSON/session merge | Linux waiting state | parity + live-tested |
| `register_dev` | standard + lite encrypted body | binary AES response/dfid merge | no | offline lifecycle-tested |
| `captcha_sent` | standard + lite Android signature | raw JSON/errors | no (sends SMS) | offline-tested |
| `login_cellphone` | standard + lite AES/RSA | secu_params decrypt/session merge | no credentials in CI | offline lifecycle-tested |
| `login_token` | standard + lite AES/RSA | secu_params decrypt/session merge | no credentials in CI | offline lifecycle-tested |
| `login_device` | standard + lite AES/RSA | raw JSON/errors | no credentials in CI | offline-tested |
| `user_detail` | standard + lite raw RSA | raw JSON/errors | no credentials in CI | offline-tested |
| `user_vip_detail` | standard + lite | raw JSON/errors | no credentials in CI | parity-tested |
| `user_playlist` | standard + lite | raw JSON/errors | no credentials in CI | parity-tested |

All thirteen endpoints have offline request coverage. Linux live tests confirmed
that `server_now` and the Web song search are anonymously reachable. The
reference project's Android `/v3/search/song` route now requires authentication,
so the public API intentionally uses KuGou's anonymous `song_search_v2` endpoint
instead. QR key generation and waiting-state polling are live-tested; successful
authorization and the encrypted SMS/token login response lifecycle are covered
offline without storing account credentials. SMS sending and authenticated
calls are intentionally not performed in CI. Lyric still needs live integration coverage. See
[`endpoint-inventory.md`](endpoint-inventory.md) for the remaining migration.

## Bindings

| Binding | Status | Verification |
|---|---|---|
| Rust API | implemented | workspace tests |
| C ABI | client/call/call-owned/session/cancel/free | Linux C compiler harness |
| Flutter/Dart | Native Assets FFI package implemented | Dart FFI tests + Linux Flutter build |
| Swift/Kotlin/Python | not implemented | none |

The Flutter build hook declares Windows, Android, and iOS Rust targets, but the
C ABI has not yet been loaded on those systems, so those targets are not
claimed as tested.
