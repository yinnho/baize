#!/usr/bin/env bash
# Build zero-dependency AArch64 Bionic shims for Pixel 5 (redfin) Adreno 620 Vulkan.
set -euo pipefail

DIR="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:-${DIR}/out}"
ZIG="$(command -v zig || true)"
[ -z "${ZIG}" ] && ZIG=/opt/homebrew/bin/zig
[ -x "${ZIG}" ] || { echo "zig not found" >&2; exit 1; }

mkdir -p "${OUT}"

"${ZIG}" cc -target aarch64-linux-musl -shared -fPIC -O2 -nostdlib -fno-builtin \
  -Wl,-soname,libandroid.so \
  -o "${OUT}/libandroid.so" "${DIR}/libandroid_stub.c"

"${ZIG}" cc -target aarch64-linux-musl -shared -fPIC -O2 -nostdlib -fno-builtin \
  -Wl,--version-script="${DIR}/libbaize_props.map" \
  -Wl,--allow-shlib-undefined -Wl,-soname,libbaize_props.so \
  -o "${OUT}/libbaize_props.so" "${DIR}/libbaize_props.c"

ls -lh "${OUT}/libandroid.so" "${OUT}/libbaize_props.so"
