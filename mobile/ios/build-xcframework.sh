#!/usr/bin/env bash
# Build FlowRuntime.xcframework from the zero-Rust C99 runtime (runtime/c_embed/*.c)
# for iOS devices (aarch64-apple-ios) and iOS Simulators
# (aarch64-apple-ios-sim + x86_64-apple-ios).
#
# Prerequisites (macOS with Xcode — zero Rust / zero Cargo):
#   xcode-select --install

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
C_EMBED_DIR="$REPO_ROOT/runtime/c_embed"
OUT_DIR="$SCRIPT_DIR/dist"
HEADER_DIR="$OUT_DIR/headers"
XCFRAMEWORK_OUT="$OUT_DIR/FlowRuntime.xcframework"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: build-xcframework.sh must run on macOS with Xcode installed." >&2
  exit 1
fi

for cmd in xcrun ar lipo xcodebuild; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "error: required tool '$cmd' not found on PATH." >&2
    exit 1
  fi
done

SRCS=(
  "$C_EMBED_DIR/flow_api.c"
  "$C_EMBED_DIR/flow_vm.c"
  "$C_EMBED_DIR/flow_json.c"
  "$C_EMBED_DIR/flow_net.c"
  "$C_EMBED_DIR/flow_threads.c"
)

rm -rf "$OUT_DIR"
mkdir -p "$HEADER_DIR" "$OUT_DIR/obj" "$OUT_DIR/device" "$OUT_DIR/sim-arm64" "$OUT_DIR/sim-x86_64" "$OUT_DIR/sim"

build_static_lib() {
  local label="$1"
  local sdk="$2"
  local arch="$3"
  local min_flag="$4"
  local out_dir="$5"
  local cc
  cc="$(xcrun --sdk "$sdk" --find clang)"
  local sysroot
  sysroot="$(xcrun --sdk "$sdk" --show-sdk-path)"

  echo "==> Building zero-Rust C99 libflow.a for $label ($arch)..."
  local objs=()
  for src in "${SRCS[@]}"; do
    local base
    base="$(basename "$src" .c)"
    local obj="$out_dir/${base}.o"
    "$cc" -std=c99 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Werror -O2 -fPIC \
      -arch "$arch" -isysroot "$sysroot" "$min_flag" \
      -I"$REPO_ROOT/include" -I"$C_EMBED_DIR" \
      -c "$src" -o "$obj"
    objs+=("$obj")
  done
  ar rcs "$out_dir/libflow.a" "${objs[@]}"
}

build_static_lib "aarch64-apple-ios" "iphoneos" "arm64" "-miphoneos-version-min=15.0" "$OUT_DIR/device"
build_static_lib "aarch64-apple-ios-sim" "iphonesimulator" "arm64" "-mios-simulator-version-min=15.0" "$OUT_DIR/sim-arm64"
build_static_lib "x86_64-apple-ios" "iphonesimulator" "x86_64" "-mios-simulator-version-min=15.0" "$OUT_DIR/sim-x86_64"

cp "$REPO_ROOT/include/flow_runtime.h" "$HEADER_DIR/flow_runtime.h"
cat > "$HEADER_DIR/module.modulemap" <<'EOF'
module CFlowRuntime {
    header "flow_runtime.h"
    export *
}
EOF

echo "==> Creating universal simulator static library..."
lipo -create \
  "$OUT_DIR/sim-arm64/libflow.a" \
  "$OUT_DIR/sim-x86_64/libflow.a" \
  -output "$OUT_DIR/sim/libflow.a"

echo "==> Packaging FlowRuntime.xcframework..."
xcodebuild -create-xcframework \
  -library "$OUT_DIR/device/libflow.a" \
  -headers "$HEADER_DIR" \
  -library "$OUT_DIR/sim/libflow.a" \
  -headers "$HEADER_DIR" \
  -output "$XCFRAMEWORK_OUT"

echo "Built $XCFRAMEWORK_OUT (zero Rust / zero Cargo)"
