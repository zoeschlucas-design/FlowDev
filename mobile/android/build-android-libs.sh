#!/usr/bin/env bash
# Build libflow.so for Android (arm64-v8a & x86_64) and place them into
# mobile/android/flow-android/src/main/jniLibs/<abi>/libflow.so.
#
# Prerequisites:
#   - Android NDK r26+ with ANDROID_NDK_HOME set
#   - Rust Android targets installed:
#       rustup target add aarch64-linux-android x86_64-linux-android

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
JNI_LIBS_DIR="$SCRIPT_DIR/flow-android/src/main/jniLibs"
API_LEVEL="${ANDROID_API_LEVEL:-24}"

if [[ -z "${ANDROID_NDK_HOME:-}" ]]; then
  echo "error: ANDROID_NDK_HOME is not set. Point it to your Android NDK installation." >&2
  exit 1
fi

HOST_OS="$(uname -s | tr '[:upper:]' '[:lower:]')"
case "$HOST_OS" in
  linux)  HOST_TAG="linux-x86_64" ;;
  darwin) HOST_TAG="darwin-x86_64" ;;
  *)
    echo "error: unsupported host OS '$HOST_OS'." >&2
    exit 1
    ;;
esac

TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/$HOST_TAG/bin"
if [[ ! -d "$TOOLCHAIN" ]]; then
  echo "error: NDK LLVM toolchain not found at $TOOLCHAIN" >&2
  exit 1
fi

cd "$REPO_ROOT"

build_target() {
  local rust_target="$1"
  local android_abi="$2"
  local clang_prefix="$3"
  local env_target
  env_target="$(echo "$rust_target" | tr '[:lower:]-' '[:upper:]_')"

  echo "==> Building libflow.so for $rust_target ($android_abi)..."
  env     "CARGO_TARGET_${env_target}_LINKER=$TOOLCHAIN/${clang_prefix}${API_LEVEL}-clang"     "CC_${rust_target}=$TOOLCHAIN/${clang_prefix}${API_LEVEL}-clang"     "AR_${rust_target}=$TOOLCHAIN/llvm-ar"     cargo build --release --lib --locked --target "$rust_target"

  mkdir -p "$JNI_LIBS_DIR/$android_abi"
  cp "$REPO_ROOT/target/$rust_target/release/libflow.so" "$JNI_LIBS_DIR/$android_abi/libflow.so"
}

build_target "aarch64-linux-android" "arm64-v8a" "aarch64-linux-android"
build_target "x86_64-linux-android" "x86_64" "x86_64-linux-android"

echo "Built Android libraries in $JNI_LIBS_DIR"
