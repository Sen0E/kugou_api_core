#!/usr/bin/env bash
set -euo pipefail

cargo build --package kugou-ffi --locked
cc -std=c11 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Werror \
  tests/ffi/harness.c -Iinclude -Ltarget/debug -lkugou_ffi \
  -Wl,-rpath,"$PWD/target/debug" -o target/kugou_ffi_harness
target/kugou_ffi_harness

