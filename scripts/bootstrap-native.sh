#!/bin/sh
# Flow Independence Stage 4A: native self-bootstrap of the core toolchain.
#
# Pure POSIX sh + awk + core utilities. Zero Python, zero Node.js.
# The Rust Stage-0 seed (flow / flowvm) is used ONLY to turn the generated
# seed.flow into the first native binary (seed_native). Everything after that
# runs under "env -i PATH=" with no Rust, Cargo, or other toolchain on PATH.
#
# Chain:
#   seed.flow --(Stage-0 flowc_native.flowb)--> seed_native
#   compiler/flowc_native.flow --(seed_native)--> s1
#   compiler/flowc_native.flow --(s1)--> s2
#   assert s1 == s2                          (byte-identical fixed point)
#   s2 --> flowc, flowvm, flowpkg, flowsdk, flowtest   (standalone native ELF64)
#   native flowc + native flowvm run every examples/*.flow with a
#   tests/fixtures/<name>.stdout fixture; native flowtest compares outputs.
#
# Usage: sh scripts/bootstrap-native.sh [OUT_DIR]
#   Stage-0 binaries: $FLOW_STAGE0 / $FLOWVM_STAGE0, else target/release,
#   target/debug, else PATH.

set -eu

root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd)
out=${1:-$root/target/native-bootstrap}
mkdir -p "$out"
out=$(CDPATH='' cd "$out" && pwd)

fail() {
    echo "bootstrap-native.sh: FAIL: $*" >&2
    exit 1
}

note() {
    echo "bootstrap-native.sh: $*"
}

find_stage0() {
    # $1 = explicit override, $2 = binary name
    if [ -n "$1" ]; then
        [ -x "$1" ] || fail "Stage-0 binary not executable: $1"
        echo "$1"
        return
    fi
    for cand in "$root/target/release/$2" "$root/target/debug/$2"; do
        if [ -x "$cand" ]; then
            echo "$cand"
            return
        fi
    done
    if command -v "$2" >/dev/null 2>&1; then
        command -v "$2"
        return
    fi
    fail "no Stage-0 $2 found (set FLOW_STAGE0 / FLOWVM_STAGE0 or build target/release)"
}

stage0_flow=$(find_stage0 "${FLOW_STAGE0:-}" flow)
stage0_vm=$(find_stage0 "${FLOWVM_STAGE0:-}" flowvm)

clean_env() {
    env -i PATH="" "$@"
}

count_lines() {
    wc -l < "$1" | tr -d ' '
}

# native_input MODE FILE -> stdin protocol for the native compilers
native_input() {
    printf '%s\n1\n' "$1"
    count_lines "$2"
    cat "$2"
}

# hex_to_bin PREFIX : decode PREFIX_BEGIN/PREFIX_END hex block on stdin to bytes
hex_to_bin() {
    awk -v begin="$1_BEGIN" -v end="$1_END" '
        BEGIN { h = "0123456789abcdef"; for (i = 0; i < 16; i++) hv[substr(h, i + 1, 1)] = i }
        $0 == begin { on = 1; next }
        $0 == end { on = 0; next }
        on && NF {
            n = length($0)
            for (i = 1; i <= n; i += 2) printf "%c", hv[substr($0, i, 1)] * 16 + hv[substr($0, i + 1, 1)]
        }
    '
}

require_marker() {
    grep -q "^$2\$" "$1" || fail "$3 produced no $2 (see $1)"
}

# compile_native COMPILER MODE SOURCE OUTBIN
compile_native() {
    native_input "$2" "$3" > "$out/.in"
    clean_env "$1" < "$out/.in" > "$out/.hex" 2> "$out/.err" || fail "native compile of $3 failed"
    require_marker "$out/.hex" FLOW_ELF_HEX_BEGIN "native compile of $3"
    hex_to_bin FLOW_ELF_HEX < "$out/.hex" > "$4"
    [ -s "$4" ] || fail "empty native binary for $3"
    chmod +x "$4"
}

# ---------------------------------------------------------------- seed.flow
note "generating seed.flow"
awk '
# compiler/native_driver.flow reduced to the unchecked seed driver.
BEGIN { q = sprintf("%c", 34); started = 0; state = 0; n = 0 }
{
    line = $0
    if (!started) { if (line ~ /^Ask /) started = 1; else next }
    if (state == 0 && prev_blank && line == "If mode is not " q "native-x64" q " and mode is not " q "native-x64-unchecked" q) { state = 1; held = 0; next }
    if (state == 1) { if (line == "End if") state = 2; next }
    if (state == 2) { state = 0; if (line == "") next }
    if (state == 0 && line == "If mode is " q "native-x64" q) { state = 3; next }
    if (state == 3) { if (line == "Otherwise") state = 4; next }
    if (state == 4) {
        if (line == "End if") { state = 0; next }
        sub(/^    /, "", line)
    }
    if (held) { buf[++n] = ""; held = 0 }
    if (line == "") { held = 1; prev_blank = 1; next }
    prev_blank = 0
    buf[++n] = line
}
END {
    while (n > 0 && buf[n] == "") n--
    for (i = 1; i <= n; i++) print buf[i]
    print ""
}
' "$root/compiler/native_driver.flow" > "$out/seed.flow"

cat "$root/compiler/frontend.flow" >> "$out/seed.flow"

awk '
# compiler/checker.flow up to (not including) "Define check expr", keeping jump block.
/^Define check expr with / { exit }
{
    if ($0 ~ /^Define jump block with / && prev == "") {
        prev = $0
        print $0
        next
    }
    print $0
    prev = $0
}
END { print "" }
' "$root/compiler/checker.flow" >> "$out/seed.flow"

cat "$root/compiler/native_x64.flow" >> "$out/seed.flow"
grep -q '^Define jump block with ' "$out/seed.flow" || fail "seed.flow lost jump block"
note "seed.flow: $(count_lines "$out/seed.flow") lines, $(wc -c < "$out/seed.flow" | tr -d ' ') bytes"

# ------------------------------------------------- Stage-0: seed -> seed_native
note "Stage-0: building compiler/flowc_native.flow bytecode with $stage0_flow"
"$stage0_flow" build "$root/compiler/flowc_native.flow" --collections -o "$out/flowc_native.stage0.flowb" \
    || fail "Stage-0 build of compiler/flowc_native.flow failed"
native_input native-x64-unchecked "$out/seed.flow" > "$out/seed_in.txt"
"$stage0_vm" "$out/flowc_native.stage0.flowb" --collections --budget 100000000000 \
    < "$out/seed_in.txt" > "$out/seed_native.hex" 2> "$out/seed_native.err" \
    || fail "Stage-0 compilation of seed.flow failed (see $out/seed_native.err)"
require_marker "$out/seed_native.hex" FLOW_ELF_HEX_BEGIN "Stage-0 seed compile"
hex_to_bin FLOW_ELF_HEX < "$out/seed_native.hex" > "$out/seed_native"
chmod +x "$out/seed_native"
note "seed_native: $(wc -c < "$out/seed_native" | tr -d ' ') bytes"

# ------------------------------------- zero-Rust: seed_native -> s1 -> s2
note "zero-Rust (env -i PATH=): seed_native -> s1 -> s2"
native_input native-x64 "$root/compiler/flowc_native.flow" > "$out/fn_in.txt"
clean_env "$out/seed_native" < "$out/fn_in.txt" > "$out/s1.hex" 2> "$out/s1.err" || fail "seed_native failed to build s1"
require_marker "$out/s1.hex" FLOW_ELF_HEX_BEGIN "seed_native s1 build"
hex_to_bin FLOW_ELF_HEX < "$out/s1.hex" > "$out/s1"
chmod +x "$out/s1"
clean_env "$out/s1" < "$out/fn_in.txt" > "$out/s2.hex" 2> "$out/s2.err" || fail "s1 failed to build s2"
require_marker "$out/s2.hex" FLOW_ELF_HEX_BEGIN "s1 s2 build"
hex_to_bin FLOW_ELF_HEX < "$out/s2.hex" > "$out/s2"
chmod +x "$out/s2"
cmp -s "$out/s1" "$out/s2" || fail "s1 and s2 differ; native compiler is not a fixed point"
note "fixed point: s1 == s2 ($(wc -c < "$out/s2" | tr -d ' ') bytes)"

# ------------------------------------------- zero-Rust native toolchain from s2
for tool in flowc:compiler/flowc.flow flowvm:runtime/flowvm.flow flowpkg:tools/flowpkg.flow flowsdk:tools/flowsdk.flow flowtest:tools/flowtest.flow; do
    name=${tool%%:*}
    src=${tool#*:}
    compile_native "$out/s2" native-x64 "$root/$src" "$out/$name"
    note "native $name: $(wc -c < "$out/$name" | tr -d ' ') bytes"
done

# --------------------------------------------------------- fixture test suite
note "running examples with fixtures through native flowc + native flowvm + native flowtest"
passed=0
for fixture in "$root"/tests/fixtures/*.stdout; do
    [ -f "$fixture" ] || continue
    name=$(basename "$fixture" .stdout)
    src="$root/examples/$name.flow"
    [ -f "$src" ] || continue

    native_input compile "$src" > "$out/.in"
    clean_env "$out/flowc" < "$out/.in" > "$out/$name.flowb.hex" 2> "$out/$name.flowc.err" \
        || fail "native flowc failed on examples/$name.flow"
    require_marker "$out/$name.flowb.hex" FLOWB_HEX_BEGIN "native flowc on examples/$name.flow"
    hex_to_bin FLOWB_HEX < "$out/$name.flowb.hex" > "$out/$name.flowb"

    {
        echo run
        wc -c < "$out/$name.flowb" | tr -d ' '
        od -An -v -tx1 "$out/$name.flowb" | awk '{ for (i = 1; i <= NF; i++) print $i }'
        echo 0
    } > "$out/$name.vm.in"
    clean_env "$out/flowvm" < "$out/$name.vm.in" > "$out/$name.vm.out" 2> "$out/$name.vm.err" \
        || fail "native flowvm failed on examples/$name.flow"
    require_marker "$out/$name.vm.out" FLOWVM_OUT_BEGIN "native flowvm on examples/$name.flow"
    awk '
        $0 == "FLOWVM_OUT_BEGIN" { on = 1; next }
        $0 == "FLOWVM_OUT_END" { on = 0; next }
        on { print }
    ' "$out/$name.vm.out" > "$out/$name.actual"

    {
        echo compare
        count_lines "$fixture"
        cat "$fixture"
        count_lines "$out/$name.actual"
        cat "$out/$name.actual"
    } > "$out/$name.flowtest.in"
    clean_env "$out/flowtest" < "$out/$name.flowtest.in" > "$out/$name.flowtest.out" 2>&1 \
        || fail "native flowtest failed on $name"
    verdict=$(grep '^FLOWTEST_' "$out/$name.flowtest.out" || true)
    case "$verdict" in
        FLOWTEST_PASS:*) ;;
        *) fail "examples/$name.flow output differs from tests/fixtures/$name.stdout ($verdict)" ;;
    esac
    cmp -s "$out/$name.actual" "$fixture" || fail "examples/$name.flow output is not byte-identical to fixture"
    note "PASS examples/$name.flow ($verdict)"
    passed=$((passed + 1))
done
[ "$passed" -gt 0 ] || fail "no examples with matching fixtures found"

rm -f "$out/.in" "$out/.hex" "$out/.err"
note "OK: fixed point s1 == s2, native flowc/flowvm/flowpkg/flowsdk/flowtest built, $passed/$passed fixture examples byte-exact (zero Rust after seed_native)"
