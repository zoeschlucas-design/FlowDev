#!/bin/sh
# Pure POSIX-shell + pure-Flow reproducible Flow SDK packager.
# Zero Python, zero Node.js, zero zip CLI, zero Rust/Cargo required on PATH.
set -eu

root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd)
arg_target=""
arg_release_dir=""
arg_out_dir=""
do_verify=0

while [ $# -gt 0 ]; do
    case "$1" in
        --target)
            shift
            [ $# -gt 0 ] || { echo "build-sdk.sh: --target requires a value" >&2; exit 2; }
            arg_target="$1"
            ;;
        --release-dir)
            shift
            [ $# -gt 0 ] || { echo "build-sdk.sh: --release-dir requires a value" >&2; exit 2; }
            arg_release_dir="$1"
            ;;
        --out-dir)
            shift
            [ $# -gt 0 ] || { echo "build-sdk.sh: --out-dir requires a value" >&2; exit 2; }
            arg_out_dir="$1"
            ;;
        --verify)
            do_verify=1
            ;;
        -h|--help)
            echo "Usage: sh sdk/build-sdk.sh [--target <triple>] [--release-dir <dir>] [--out-dir <dir>] [--verify]"
            exit 0
            ;;
        *)
            echo "build-sdk.sh: unknown argument: $1" >&2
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

target="${arg_target:-$(detect_target)}"
case "$target" in
    *[!A-Za-z0-9_-]*|"")
        echo "build-sdk.sh: invalid target: $target" >&2
        exit 2
        ;;
esac

version=$(awk -F'"' '/^version[[:space:]]*=/ { print $2; exit }' "$root/Cargo.toml")
version="${version:-1.0.0}"

suffix=""
case "$target" in
    *windows*) suffix=".exe" ;;
esac

if [ -n "$arg_release_dir" ]; then
    release="$arg_release_dir"
elif [ -n "$arg_target" ] && [ -d "$root/target/$arg_target/release" ]; then
    release="$root/target/$arg_target/release"
else
    release="$root/target/release"
fi

out="${arg_out_dir:-$root/target/sdk}"
stage_parent="$out/$target"
stage="$stage_parent/Flow"

for bin_name in flow flowvm flowpkg; do
    if [ ! -f "$release/$bin_name$suffix" ]; then
        echo "build-sdk.sh: missing release binary: $release/$bin_name$suffix" >&2
        exit 1
    fi
done

# POSIX SHA-256 helper
file_sha256() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        echo "build-sdk.sh: sha256sum or shasum required" >&2
        exit 1
    fi
}

# Fast endian-independent IEEE 802.3 CRC-32 using gzip trailer
file_crc32() {
    gzip -1 -c "$1" | tail -c 8 | head -c 4 | od -An -tu1 -v | awk '
        {
            for (i = 1; i <= NF; i++) {
                b[n++] = $i
            }
        }
        END {
            printf "%.0f\n", b[0] + b[1]*256 + b[2]*65536 + b[3]*16777216
        }
    '
}

# Pure POSIX awk hex-to-raw-bytes decoder (handles 0x00..0xff safely under LC_ALL=C)
hex_to_bin() {
    LC_ALL=C awk '
    BEGIN {
        h = "0123456789abcdef"
        for (i = 0; i < 16; i++) {
            hv[substr(h, i + 1, 1)] = i
            hv[toupper(substr(h, i + 1, 1))] = i
        }
    }
    {
        gsub(/[^0-9a-fA-F]/, "")
        n = length($0)
        for (i = 1; i <= n; i += 2) {
            printf "%c", hv[substr($0, i, 1)] * 16 + hv[substr($0, i + 1, 1)]
        }
    }'
}

# Deterministic DOS time & date from SOURCE_DATE_EPOCH (default 2026-01-01 00:00:00 UTC)
compute_dos_datetime() {
    if [ -z "${SOURCE_DATE_EPOCH:-}" ]; then
        echo "0 23585"
        return
    fi
    awk -v epoch="$SOURCE_DATE_EPOCH" '
    BEGIN {
        sec = epoch % 60; if (sec < 0) sec += 60
        mins_total = (epoch - sec) / 60
        min = mins_total % 60; if (min < 0) min += 60
        hrs_total = (mins_total - min) / 60
        hr = hrs_total % 24; if (hr < 0) hr += 24
        z = (hrs_total - hr) / 24 + 719468
        era = int((z >= 0 ? z : z - 146096) / 146097)
        doe = z - era * 146097
        yoe = int((doe - int(doe/1460) + int(doe/36524) - int(doe/146096)) / 365)
        y = yoe + era * 400
        doy = doe - (365 * yoe + int(yoe/4) - int(yoe/100))
        mp = int((5 * doy + 2) / 153)
        d = doy - int((153 * mp + 2) / 5) + 1
        m = mp + (mp < 10 ? 3 : -9)
        if (m <= 2) y += 1
        if (y < 1980) { y = 1980; m = 1; d = 1; hr = 0; min = 0; sec = 0 }
        dostime = hr * 2048 + min * 32 + int(sec / 2)
        dosdate = (y - 1980) * 512 + m * 32 + d
        printf "%d %d\n", dostime, dosdate
    }'
}

tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/flow-build-sdk.XXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT

# 1. Stage SDK layout (matching sdk/package.py)
rm -rf "$stage"
mkdir -p "$stage/bin" "$stage/tools" "$stage/editor"

for bin_name in flow flowvm flowpkg; do
    cp "$release/$bin_name$suffix" "$stage/bin/$bin_name$suffix"
    chmod 755 "$stage/bin/$bin_name$suffix"
done

cp -R "$root/sdk/icons" "$stage/icons"

for doc in \
    LICENSE \
    README.md \
    FLOW_SPEC.md \
    PROJECT_STATE.md \
    sdk/INSTALL.md \
    docs/FLOWB.md \
    docs/COLLECTIONS.md \
    docs/PACKAGES.md \
    docs/NATIVE.md \
    docs/TARGETS.md \
    docs/FFI_AND_MEMORY.md \
    docs/WASM.md \
    docs/SELF_HOSTING.md \
    docs/INDEPENDENCE.md \
    sdk/wasm-runner.html \
    FLOW_VISION.md \
    FLOW_CAPABILITIES.md
do
    cp "$root/$doc" "$stage/"
done

cp -R "$root/stdlib" "$stage/stdlib"
cp -R "$root/examples" "$stage/examples"
cp -R "$root/compiler" "$stage/compiler"
cp "$root/tools/select-version.flow" "$stage/tools/"
cp "$root/tools/flowpkg.flow" "$stage/tools/"
cp "$root/tools/flowsdk.flow" "$stage/tools/"

cp "$root/editors/vscode/README.md" "$stage/editor/"
vsix="$root/editors/vscode/flow-language-$version.vsix"
if [ -f "$vsix" ]; then
    cp "$vsix" "$stage/editor/"
    if command -v unzip >/dev/null 2>&1; then
        for ext_file in server.js ThirdPartyNotices.txt fsv.tsv; do
            unzip -p "$vsix" "extension/dist/$ext_file" > "$stage/editor/$ext_file"
        done
    fi
fi

if [ -z "$suffix" ]; then
    cp "$root/sdk/install.sh" "$stage/install.sh"
    chmod 755 "$stage/install.sh"
    cp "$root/sdk/verify.sh" "$stage/verify.sh"
    chmod 755 "$stage/verify.sh"
else
    cp "$root/sdk/path.ps1" "$stage/path.ps1"
    cp "$root/sdk/windows/flow-action.cmd" "$stage/bin/flow-action.cmd"
fi

# 2. Compile pure-Flow SDK helper (tools/flowsdk.flow) using staged flow binary
flow_exe="$stage/bin/flow$suffix"
flowvm_exe="$stage/bin/flowvm$suffix"
flowsdk_img="$tmp_dir/flowsdk.flowb"
"$flow_exe" build --collections "$stage/tools/flowsdk.flow" -o "$flowsdk_img"

# 3. Generate canonical sorted SHA256SUMS via tools/flowsdk.flow (manifest-digests)
(cd "$stage" && find . -type f ! -name SHA256SUMS ! -name SHA256SUMS.sig | sed 's|^\./||' | LC_ALL=C sort) > "$tmp_dir/stage_files.txt"
file_count=$(wc -l < "$tmp_dir/stage_files.txt" | tr -d ' ')

{
    printf 'manifest-digests\n%s\n' "$file_count"
    while IFS= read -r rel; do
        dig=$(file_sha256 "$stage/$rel")
        printf '%s\n%s\n' "$rel" "$dig"
    done < "$tmp_dir/stage_files.txt"
} | "$flowvm_exe" "$flowsdk_img" --budget 50000000 > "$tmp_dir/manifest.out"

awk '/^FLOWSDK_MANIFEST_BEGIN$/{f=1;next}/^FLOWSDK_MANIFEST_END$/{f=0}f' "$tmp_dir/manifest.out" > "$stage/SHA256SUMS"
if [ ! -s "$stage/SHA256SUMS" ]; then
    echo "build-sdk.sh: failed to generate SHA256SUMS" >&2
    cat "$tmp_dir/manifest.out" >&2
    exit 1
fi

# 4. Build deterministic PKZIP archive using tools/flowsdk.flow (zip-stream) + POSIX cat
dos_pair=$(compute_dos_datetime)
dos_time=$(echo "$dos_pair" | awk '{print $1}')
dos_date=$(echo "$dos_pair" | awk '{print $2}')

cp "$tmp_dir/stage_files.txt" "$tmp_dir/zip_files.txt"
printf 'SHA256SUMS\n' >> "$tmp_dir/zip_files.txt"
zip_count=$(wc -l < "$tmp_dir/zip_files.txt" | tr -d ' ')

{
    printf 'zip-stream\n%s\n%s\n%s\n' "$dos_time" "$dos_date" "$zip_count"
    while IFS= read -r rel; do
        f="$stage/$rel"
        is_exec=0
        case "$rel" in
            bin/*|install.sh|verify.sh) is_exec=1 ;;
        esac
        sz=$(wc -c < "$f" | tr -d ' ')
        crc=$(file_crc32 "$f")
        printf 'Flow/%s\n%s\n%s\n%s\n' "$rel" "$is_exec" "$sz" "$crc"
    done < "$tmp_dir/zip_files.txt"
} | "$flowvm_exe" "$flowsdk_img" --budget 50000000 > "$tmp_dir/zip_plan.out"

if grep -q '^FLOWSDK_ERR:' "$tmp_dir/zip_plan.out"; then
    echo "build-sdk.sh: flowsdk.flow zip-stream failed:" >&2
    grep '^FLOWSDK_ERR:' "$tmp_dir/zip_plan.out" >&2
    exit 1
fi

bundle_name="Flow-$version-$target.zip"
bundle="$out/$bundle_name"
rm -f "$bundle"
: > "$bundle"

while IFS= read -r line; do
    case "$line" in
        FLOWSDK_ZIP_LFH:*)
            rest="${line#FLOWSDK_ZIP_LFH:}"
            arcname="${rest%%:*}"
            lfh_hex="${rest#*:}"
            printf '%s\n' "$lfh_hex" | hex_to_bin >> "$bundle"
            cat "$stage_parent/$arcname" >> "$bundle"
            ;;
        FLOWSDK_ZIP_TAIL:*)
            tail_hex="${line#FLOWSDK_ZIP_TAIL:}"
            printf '%s\n' "$tail_hex" | hex_to_bin >> "$bundle"
            ;;
    esac
done < "$tmp_dir/zip_plan.out"

bundle_digest=$(file_sha256 "$bundle")
printf '%s  %s\n' "$bundle_digest" "$bundle_name" > "$out/$bundle_name.sha256"

# 5. Optional --verify
if [ "$do_verify" -eq 1 ]; then
    if command -v unzip >/dev/null 2>&1; then
        unzip -t "$bundle" >/dev/null
    fi
    verify_ext="$tmp_dir/verify_ext"
    mkdir -p "$verify_ext"
    unzip -q "$bundle" -d "$verify_ext"
    vstage="$verify_ext/Flow"

    # Verify SHA256SUMS via tools/flowsdk.flow verify-digests
    ecnt=$(wc -l < "$vstage/SHA256SUMS" | tr -d ' ')
    (cd "$vstage" && find . -type f ! -name SHA256SUMS ! -name SHA256SUMS.sig | sed 's|^\./||' | LC_ALL=C sort) > "$tmp_dir/v_actual.txt"
    acnt=$(wc -l < "$tmp_dir/v_actual.txt" | tr -d ' ')
    {
        printf 'verify-digests\n%s\n' "$ecnt"
        awk '{ print $1; sub(/^[^[:space:]]+[[:space:]]+/, ""); print $0 }' "$vstage/SHA256SUMS"
        printf '%s\n' "$acnt"
        while IFS= read -r rel; do
            dig=$(file_sha256 "$vstage/$rel")
            printf '%s\n%s\n' "$rel" "$dig"
        done < "$tmp_dir/v_actual.txt"
    } | "$flowvm_exe" "$flowsdk_img" --budget 50000000 > "$tmp_dir/verify_manifest.out"

    if ! grep -q "^FLOWSDK_VERIFY_OK:$ecnt$" "$tmp_dir/verify_manifest.out"; then
        echo "build-sdk.sh: manifest verification failed:" >&2
        cat "$tmp_dir/verify_manifest.out" >&2
        exit 1
    fi

    # Check versions & examples on both flow and flowvm
    "$vstage/bin/flow$suffix" --version >/dev/null
    "$vstage/bin/flowvm$suffix" --version >/dev/null
    "$vstage/bin/flowpkg$suffix" --version >/dev/null

    for src in "$vstage"/examples/*.flow; do
        [ -f "$src" ] || continue
        if grep -q '^Extern "' "$src"; then continue; fi
        stem=$(basename "$src" .flow)
        case "$stem" in
            json_demo|http_echo|concurrency_channels) continue ;;
        esac
        expected="$root/tests/fixtures/$stem.stdout"
        "$vstage/bin/flow$suffix" "$src" > "$tmp_dir/$stem.flow.out"
        if [ -f "$expected" ] && ! cmp -s "$tmp_dir/$stem.flow.out" "$expected"; then
            echo "build-sdk.sh: flow output mismatch for $stem" >&2
            exit 1
        fi
        "$vstage/bin/flow$suffix" build "$src" -o "$tmp_dir/$stem.flowb"
        "$vstage/bin/flowvm$suffix" "$tmp_dir/$stem.flowb" > "$tmp_dir/$stem.vm.out"
        if [ -f "$expected" ] && ! cmp -s "$tmp_dir/$stem.vm.out" "$expected"; then
            echo "build-sdk.sh: flowvm output mismatch for $stem" >&2
            exit 1
        fi
    done
    echo "All SDK source, bytecode, archive, and SHA256SUMS checks passed (zero Python/Node/zip)"
fi

echo "$bundle"
