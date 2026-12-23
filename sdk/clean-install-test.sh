#!/bin/sh
# Pure POSIX-shell clean-machine SDK install, verify, flowpkg, and uninstall test.
# Zero Python, zero Node.js, zero Rust/Cargo required on PATH.
set -eu

root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd)
bundle=""

while [ $# -gt 0 ]; do
    case "$1" in
        --bundle)
            shift
            [ $# -gt 0 ] || { echo "clean-install-test.sh: --bundle requires a value" >&2; exit 2; }
            bundle="$1"
            ;;
        -h|--help)
            echo "Usage: sh sdk/clean-install-test.sh [--bundle <path-to-sdk.zip>]"
            exit 0
            ;;
        *)
            echo "clean-install-test.sh: unknown argument: $1" >&2
            exit 2
            ;;
    esac
    shift
done

detect_target() {
    os=$(uname -s)
    arch=$(uname -m)
    case "$os:$arch" in
        Linux:x86_64) echo "x86_64-unknown-linux-gnu" ;;
        Linux:aarch64|Linux:arm64) echo "aarch64-unknown-linux-gnu" ;;
        Darwin:arm64|Darwin:aarch64) echo "aarch64-apple-darwin" ;;
        Darwin:x86_64) echo "x86_64-apple-darwin" ;;
        *) echo "unknown-$os-$arch" | tr '[:upper:]' '[:lower:]' ;;
    esac
}

if [ -z "$bundle" ]; then
    version=$(awk -F'"' '/^version[[:space:]]*=/ { print $2; exit }' "$root/Cargo.toml")
    version="${version:-1.0.0}"
    target=$(detect_target)
    bundle="$root/target/sdk/Flow-$version-$target.zip"
fi

if [ ! -f "$bundle" ]; then
    echo "clean-install-test.sh: SDK bundle not found: $bundle" >&2
    exit 1
fi

file_sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        echo "clean-install-test.sh: sha256sum or shasum required" >&2
        exit 1
    fi
}

tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/flow-clean-install.XXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT

extract_dir="$tmp_dir/extract"
clean_home="$tmp_dir/home"
prefix="$tmp_dir/custom-prefix"
mkdir -p "$extract_dir" "$clean_home"

# 1. Extract SDK ZIP
unzip -q "$bundle" -d "$extract_dir"
sdk_src="$extract_dir/Flow"
if [ ! -d "$sdk_src" ] || [ ! -f "$sdk_src/SHA256SUMS" ]; then
    echo "clean-install-test.sh: extracted SDK missing Flow/ or SHA256SUMS" >&2
    exit 1
fi

# 2. Verify SHA256SUMS via bundled tools/flowsdk.flow
flowsdk_img="$tmp_dir/flowsdk.flowb"
"$sdk_src/bin/flow" build --collections "$sdk_src/tools/flowsdk.flow" -o "$flowsdk_img"

ecnt=$(wc -l < "$sdk_src/SHA256SUMS" | tr -d ' ')
(cd "$sdk_src" && find . -type f ! -name SHA256SUMS ! -name SHA256SUMS.sig | sed 's|^\./||' | LC_ALL=C sort) > "$tmp_dir/actual.txt"
acnt=$(wc -l < "$tmp_dir/actual.txt" | tr -d ' ')

{
    printf 'verify-digests\n%s\n' "$ecnt"
    awk '{ print $1; sub(/^[^[:space:]]+[[:space:]]+/, ""); print $0 }' "$sdk_src/SHA256SUMS"
    printf '%s\n' "$acnt"
    while IFS= read -r rel; do
        dig=$(file_sha256 "$sdk_src/$rel")
        printf '%s\n%s\n' "$rel" "$dig"
    done < "$tmp_dir/actual.txt"
} | "$sdk_src/bin/flowvm" "$flowsdk_img" --budget 50000000 > "$tmp_dir/verify.out"

if ! grep -q "^FLOWSDK_VERIFY_OK:$ecnt$" "$tmp_dir/verify.out"; then
    echo "clean-install-test.sh: SHA256SUMS verification failed:" >&2
    cat "$tmp_dir/verify.out" >&2
    exit 1
fi

# Build a strictly stripped PATH containing NO rustc, cargo, python3, python, or node
stripped_bin="$tmp_dir/stripped-bin"
mkdir -p "$stripped_bin"
for cmd in sh awk sed od printf sha256sum shasum unzip cat cmp cp mv rm mkdir chmod grep find sort wc tr mktemp dirname basename head tail; do
    if p=$(command -v "$cmd" 2>/dev/null); then
        ln -sf "$p" "$stripped_bin/$cmd"
    fi
done

# 3. Install into clean HOME/PREFIX in stripped environment
env -i HOME="$clean_home" SHELL=/bin/sh PATH="$stripped_bin" PREFIX="$prefix" \
    sh "$sdk_src/install.sh" >/dev/null

# 4. Run installed verify.sh in stripped environment
env -i HOME="$clean_home" SHELL=/bin/sh PATH="$stripped_bin" \
    sh "$prefix/verify.sh"

# 5. Test bundled tools/flowpkg.flow in stripped environment
flowpkg_img="$tmp_dir/flowpkg.flowb"
env -i HOME="$clean_home" SHELL=/bin/sh PATH="$stripped_bin" \
    "$prefix/bin/flow" build --collections "$prefix/tools/flowpkg.flow" -o "$flowpkg_img"

env -i HOME="$clean_home" SHELL=/bin/sh PATH="$stripped_bin" \
    "$prefix/bin/flowvm" "$flowpkg_img" --budget 50000000 <<'EOF' > "$tmp_dir/flowpkg.out"
lock
1
math ^1.0.0
1
math
1.2.0
0
1
Say "hi"
EOF

if ! grep -q 'FlowLock 1' "$tmp_dir/flowpkg.out" || ! grep -q 'math 1.2.0' "$tmp_dir/flowpkg.out"; then
    echo "clean-install-test.sh: tools/flowpkg.flow resolve check failed:" >&2
    cat "$tmp_dir/flowpkg.out" >&2
    exit 1
fi

# 6. Uninstall cleanly in stripped environment
env -i HOME="$clean_home" SHELL=/bin/sh PATH="$stripped_bin" PREFIX="$prefix" \
    sh "$prefix/install.sh" --uninstall >/dev/null

if [ -e "$prefix" ]; then
    echo "clean-install-test.sh: install prefix still exists after uninstall: $prefix" >&2
    exit 1
fi
if [ -f "$clean_home/.profile" ] && grep -Fq "$prefix/bin" "$clean_home/.profile"; then
    echo "clean-install-test.sh: PATH entry still in .profile after uninstall" >&2
    exit 1
fi

echo "Clean-machine Flow SDK install, verify, flowpkg, and uninstall test passed (zero Rust/Cargo/Python/Node)."
