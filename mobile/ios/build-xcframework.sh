#!/usr/bin/env bash
# Build FlowRuntime.xcframework for iOS devices (aarch64-apple-ios) and
# iOS Simulators (aarch64-apple-ios-sim + x86_64-apple-ios).
#
# Prerequisites (macOS with Xcode & Rustup):
#   rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
#   xcode-select --install

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
OUT_DIR="$SCRIPT_DIR/dist"
HEADER_DIR="$OUT_DIR/headers"
XCFRAMEWORK_OUT="$OUT_DIR/FlowRuntime.xcframework"

if [[ "$(uname -s)" != "Darwin" ]]; then
  echo "error: build-xcframework.sh must run on macOS with Xcode installed." >&2
  exit 1
fi

for cmd in cargo lipo xcodebuild; do
  if ! command -v "$cmd" >/dev/null 2>&1; then
    echo "error: required tool '$cmd' not found on PATH." >&2
    exit 1
  fi
done

cd "$REPO_ROOT"

echo "==> Building libflow.a for aarch64-apple-ios (device)..."
cargo build --release --lib --locked --target aarch64-apple-ios

echo "==> Building libflow.a for aarch64-apple-ios-sim (Apple Silicon simulator)..."
cargo build --release --lib --locked --target aarch64-apple-ios-sim

echo "==> Building libflow.a for x86_64-apple-ios (Intel simulator)..."
cargo build --release --lib --locked --target x86_64-apple-ios

rm -rf "$OUT_DIR"
mkdir -p "$HEADER_DIR" "$OUT_DIR/sim"

cp "$REPO_ROOT/include/flow_runtime.h" "$HEADER_DIR/flow_runtime.h"
cat > "$HEADER_DIR/module.modulemap" <<'EOF'
module CFlowRuntime {
    header "flow_runtime.h"
    export *
}
EOF

echo "==> Creating universal simulator static library..."
lipo -create   "$REPO_ROOT/target/aarch64-apple-ios-sim/release/libflow.a"   "$REPO_ROOT/target/x86_64-apple-ios/release/libflow.a"   -output "$OUT_DIR/sim/libflow.a"

echo "==> Packaging FlowRuntime.xcframework..."
xcodebuild -create-xcframework   -library "$REPO_ROOT/target/aarch64-apple-ios/release/libflow.a"   -headers "$HEADER_DIR"   -library "$OUT_DIR/sim/libflow.a"   -headers "$HEADER_DIR"   -output "$XCFRAMEWORK_OUT"

echo "Built $XCFRAMEWORK_OUT"
