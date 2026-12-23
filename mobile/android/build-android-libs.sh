#!/usr/bin/env bash
# Build libflow.so for Android (arm64-v8a & x86_64) directly from the zero-Rust
# C99 runtime (runtime/c_embed/*.c) and place them into
# mobile/android/flow-android/src/main/jniLibs/<abi>/libflow.so.
#
# Prerequisites (zero Rust / zero Cargo):
#   - Android NDK r26+ with ANDROID_NDK_HOME set

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
C_EMBED_DIR="$REPO_ROOT/runtime/c_embed"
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

SRCS=(
  "$C_EMBED_DIR/flow_api.c"
  "$C_EMBED_DIR/flow_vm.c"
  "$C_EMBED_DIR/flow_json.c"
  "$C_EMBED_DIR/flow_net.c"
  "$C_EMBED_DIR/flow_threads.c"
)

build_target() {
  local triple="$1"
  local android_abi="$2"
  local cc="$TOOLCHAIN/${triple}${API_LEVEL}-clang"

  echo "==> Building zero-Rust C99 libflow.so for $triple ($android_abi)..."
  mkdir -p "$JNI_LIBS_DIR/$android_abi"
  "$cc" -std=c99 -D_POSIX_C_SOURCE=200809L -Wall -Wextra -Werror -O2 -fPIC -shared \
    -I"$REPO_ROOT/include" -I"$C_EMBED_DIR" \
    "${SRCS[@]}" \
    -o "$JNI_LIBS_DIR/$android_abi/libflow.so"
}

build_target "aarch64-linux-android" "arm64-v8a"
build_target "x86_64-linux-android" "x86_64"

echo "Built zero-Rust C99 Android libraries in $JNI_LIBS_DIR"
