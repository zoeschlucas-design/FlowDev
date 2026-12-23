#!/bin/sh
# Pure POSIX-shell self-verification for the distributed Flow SDK.
# Requires ONLY standard POSIX utilities + the installed Flow binaries
# (zero Rust, Cargo, Python, or Node.js).
set -eu

sdk_dir=$(CDPATH='' cd "$(dirname "$0")" && pwd)
bin_dir="$sdk_dir/bin"

if [ ! -x "$bin_dir/flow" ] || [ ! -x "$bin_dir/flowvm" ] || [ ! -x "$bin_dir/flowpkg" ]; then
    echo "Flow SDK verify: missing binaries in $bin_dir" >&2
    exit 1
fi

# 1. Verify SHA256SUMS manifest
if [ -f "$sdk_dir/SHA256SUMS" ]; then
    if command -v sha256sum >/dev/null 2>&1; then
        (cd "$sdk_dir" && sha256sum -c SHA256SUMS >/dev/null)
    elif command -v shasum >/dev/null 2>&1; then
        (cd "$sdk_dir" && shasum -a 256 -c SHA256SUMS >/dev/null)
    else
        echo "Flow SDK verify: sha256sum/shasum not found" >&2
        exit 1
    fi
fi

# 2. Check tool versions
"$bin_dir/flow" --version >/dev/null
"$bin_dir/flowvm" --version >/dev/null
"$bin_dir/flowpkg" --version >/dev/null

# Helper: decode hex on stdin to raw bytes on stdout using pure POSIX awk + sh printf
hex_to_bin() {
    awk '
    BEGIN {
        for (i = 0; i < 16; i++) {
            hex[substr("0123456789abcdef", i + 1, 1)] = i
            hex[substr("0123456789ABCDEF", i + 1, 1)] = i
        }
        cnt = 0
    }
    {
        gsub(/[^0-9a-fA-F]/, "")
        n = length($0)
        for (i = 1; i <= n; i += 2) {
            v = hex[substr($0, i, 1)] * 16 + hex[substr($0, i + 1, 1)]
            printf "\\0%03o", v
            cnt++
            if (cnt % 64 == 0) printf "\n"
        }
    }
    END {
        if (cnt % 64 != 0) printf "\n"
    }
    ' | while IFS= read -r chunk || [ -n "$chunk" ]; do
        printf '%b' "$chunk"
    done
}

tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/flow-sdk-verify.XXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT

# 3. Execute all bundled examples on both flow and flowvm
ex_count=0
for src in "$sdk_dir"/examples/*.flow; do
    [ -f "$src" ] || continue
    if grep -q '^Extern "' "$src"; then continue; fi
    name=$(basename "$src" .flow)
    case "$name" in
        json_demo|http_echo|concurrency_channels) continue ;;
    esac
    "$bin_dir/flow" "$src" > "$tmp_dir/$name.flow.out"
    "$bin_dir/flow" build "$src" -o "$tmp_dir/$name.flowb"
    "$bin_dir/flowvm" "$tmp_dir/$name.flowb" > "$tmp_dir/$name.vm.out"
    if ! cmp -s "$tmp_dir/$name.flow.out" "$tmp_dir/$name.vm.out"; then
        echo "Flow SDK verify: output mismatch between flow and flowvm for $name" >&2
        exit 1
    fi
    ex_count=$((ex_count + 1))
done

if [ "$ex_count" -eq 0 ]; then
    echo "Flow SDK verify: no examples found in $sdk_dir/examples" >&2
    exit 1
fi

# 4. Run the bundled self-hosted Flow compiler (compiler/flowc.flow) to compile examples/factorial.flow
if [ ! -f "$sdk_dir/compiler/flowc.flow" ]; then
    echo "Flow SDK verify: missing compiler/flowc.flow" >&2
    exit 1
fi

"$bin_dir/flow" build "$sdk_dir/compiler/flowc.flow" --collections -o "$tmp_dir/flowc.flowb"
fac_src="$sdk_dir/examples/factorial.flow"
fac_lines=$(wc -l < "$fac_src" | tr -d ' ')
{
    printf 'compile\n0\n%s\n' "$fac_lines"
    cat "$fac_src"
} | "$bin_dir/flowvm" "$tmp_dir/flowc.flowb" --budget 50000000 > "$tmp_dir/fac.hex.out"

awk '/FLOWB_HEX_BEGIN/{f=1;next}/FLOWB_HEX_END/{f=0}f' "$tmp_dir/fac.hex.out" \
    | hex_to_bin > "$tmp_dir/fac.selfhost.flowb"

"$bin_dir/flowvm" check "$tmp_dir/fac.selfhost.flowb" >/dev/null
fac_out=$("$bin_dir/flowvm" "$tmp_dir/fac.selfhost.flowb")
if [ "$fac_out" != "120" ]; then
    echo "Flow SDK verify: expected self-hosted factorial output '120', got '$fac_out'" >&2
    exit 1
fi

echo "Flow SDK self-verification passed ($ex_count examples + SHA256SUMS + self-hosted flowc.flow -> factorial=120; zero Rust/Cargo/Python/Node)."
