# ADR 0001: Workspace boundaries

Status: accepted

`kugou-api` is the only business and protocol implementation. It must remain
independent of Flutter and language-specific FFI. `kugou-ffi` depends on the
core and exposes only a small C ABI. `xtask` owns repository automation and is
never linked into shipped libraries.

This dependency direction keeps protocol behavior testable without a platform
runtime and prevents bindings from becoming competing implementations.

