# ADR 0002: Flutter uses Native Assets over the stable C ABI

- Status: accepted
- Date: 2026-08-11

Flutter 3.38 and newer recommends `package_ffi` with build hooks for native
code. The Flutter package therefore uses `native_toolchain_rust` to build the
existing `kugou-ffi` crate and uses generated Dart C bindings. This avoids a
second Rust runtime and generated bridge API while preserving one ABI for all
foreign hosts.

Dart delivers `NativeCallable.listener` callbacks asynchronously on the
creating isolate. Borrowed callback bytes would be invalid before Dart reads
them, so ABI v2 adds `kg_client_call_owned`. Its payload stays allocated until
Dart calls `kg_owned_bytes_free`. The borrowed `kg_client_call` remains for C
hosts whose callback executes synchronously.

This decision can be revisited if Flutter Native Assets cannot satisfy a
future platform requirement or if typed bridge generation materially reduces
maintenance cost.
