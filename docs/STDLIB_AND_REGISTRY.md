# Flow Standard Library (`stdlib/`) & `flowpkg` Registry

Flow ships a modular, pure-Flow standard library under `stdlib/` and an offline-capable, SHA-256-verified package registry workflow in `flowpkg`.

Every stdlib package is a normal Flow module with a `Flow.pkg` manifest (`1.0.0`) and `src/lib.flow`, verified with `flow check --modules --collections` and importable via `Use "<pkg>" as <alias>`.

---

## Standard Library Packages (`stdlib/`)

> Note: Flow identifiers are English phrases without reserved words (such as `is`, `byte`, `repeat`, or `text`). All functions below are exported from their respective `src/lib.flow` and invoked with `result of <alias>'s <name> with (...)`.

### 1. `stdlib/math` (`1.0.0`)
Integer math utilities:
- `abs(n)` — absolute value of a whole number
- `min(x, y)` / `max(x, y)` — smaller / larger of two whole numbers
- `clamp(v, lo, hi)` — clamps `v` into `[lo, hi]`
- `pow(base, exp)` — integer exponentiation by squaring
- `gcd(x, y)` / `lcm(x, y)` — greatest common divisor / least common multiple
- `even check(n)` / `odd check(n)` — parity predicates
- `int div(x, y)` / `int rem(x, y)` — truncating integer division and remainder

### 2. `stdlib/strings` (`1.0.0`)
Text inspection and formatting helpers:
- `empty check(s)` — returns `true` if `length of s is 0`
- `starts prefix code(s, target)` — checks whether first byte of `s` equals `target`
- `dup str(s, n)` — repeats `s` `n` times
- `pad left(s, width, fill)` — left-pads `s` to `width` using `fill`
- `join ints(xs, sep)` — joins a `list of whole number` with separator `sep`
- `tally code(s, target)` — counts occurrences of byte value `target` in `s`
- `ascii char(b)` — converts an ASCII byte value to single-character text
- `slice str(s, start, finish)` — 1-based inclusive substring slice

### 3. `stdlib/json` (`1.0.0`)
Pure-Flow JSON escaper, builder helpers, and structural validator:
- `escape str(s)` — escapes `"`, `\`, `\n`, `\r`, `\t`, `\b`, `\f`, and control characters (`\u00XX`)
- `quote str(s)` — wraps escaped string in JSON double quotes
- `encode int(n)` / `encode flag(v)` / `encode null()` — scalar JSON emitters
- `encode array(items)` — formats a `list of text` of raw JSON values as `[...]`
- `encode pair(k, raw val)` — formats `"k":raw_val`
- `encode object(pairs)` — formats a `list of text` of encoded pairs as `{...}`
- `valid json(s)` — validates JSON values (strings with escape rules, numbers, booleans, `null`, nested arrays and objects)

### 4. `stdlib/crypto` (`1.0.0`)
Pure-Flow checksums, hashing, hex encoding, and constant-time comparison:
- `adler32(s)` — RFC 1950 Adler-32 checksum (mod 65521)
- `fnv1a(s)` — FNV-1a 32-bit hash
- `crc32(s)` — IEEE 802.3 CRC-32 checksum
- `hex octet(b)` — 2-digit lowercase hex for a byte
- `hex u32(v)` — 8-digit lowercase hex for a 32-bit unsigned integer
- `hex encode(s)` — lowercase hex encoding of all bytes of `s`
- `const time eq(lhs, rhs)` — constant-time byte-by-byte equality check

### 5. `stdlib/http` (`1.0.0`)
Pure-Flow HTTP/1.1 framing and URL query codec:
- `status phrase(code)` — standard HTTP reason phrase lookup (`200` -> `"OK"`, `404` -> `"Not Found"`, etc.)
- `format request(verb, path, host, body)` — formats an HTTP/1.1 request with `Host`, `Content-Length`, and `\r\n` framing
- `format response(code, media, body)` — formats an HTTP/1.1 response with status line, `Content-Type`, `Content-Length`, and body
- `url encode(s)` / `url decode(s)` — RFC 3986 percent-encoding and decoding
- `query lookup(qs, target)` — parses `k1=v1&k2=v2` (with optional leading `?`) and returns the URL-decoded value for `target`

### 6. `stdlib/fs` (`1.0.0`)
Pure-Flow path helpers and traversal guard:
- `path join(left, right)` — joins path segments without duplicate `/`
- `basename(p)` — final path component
- `dirname(p)` — parent directory (`"."` or `"/"` as appropriate)
- `extension(p)` — file extension after the last `.` in the basename (ignoring leading dots)
- `safe rel path(p)` — rejects empty paths, absolute paths (`/`, `\`), drive prefixes (`C:`), NUL bytes, and `..` segments

### 7. `stdlib/time` (`1.0.0`)
Pure-Flow duration, calendar, and ISO-8601 date utilities:
- `ms secs(ms)` — converts milliseconds to whole seconds
- `secs hms(total secs)` — formats seconds as zero-padded `HH:MM:SS`
- `leap year(yr)` — Gregorian leap year rule
- `month days(yr, mo)` — days in a given month (28/29/30/31, 0 for invalid month)
- `format iso date(yr, mo, dy)` — formats zero-padded `YYYY-MM-DD`

---

## `flowpkg` Project & Registry Commands

`flowpkg` preserves all existing offline lockfile commands (`lock`, `install --locked`, `install --from-lock`, `verify`) and adds project scaffolding and local/offline registry commands:

### `flowpkg init <name>`
Scaffolds a new Flow project in the current directory with:
- `Flow.pkg` containing `# name:`, `# version: 1.0.0`, and `# description:` metadata headers (100% compatible with `FlowLock 1` and `flow --modules`)
- `src/main.flow` starter entry point

### `flowpkg add <name> <constraint>`
Adds or updates a dependency constraint (exact `1.0.0` or caret `^1.0.0`) in `Flow.pkg`.

### `flowpkg publish --registry <dir> [--path <pkg_dir>]`
Packages a Flow module into a deterministic local registry:
- Reads `Flow.pkg` metadata (`# name:`, `# version:`, `# description:`) and source (`src/lib.flow`, `main.flow`, or `src/main.flow`)
- Computes a pure-Rust FIPS 180-4 SHA-256 checksum over the canonical package payload
- Writes `<registry>/packages/<name>-<version>/{Flow.pkg,main.flow,SHA256}`
- Updates the sorted tab-separated index `<registry>/index/<name>.tsv` (`version\tsha256\tdeps\tdescription`)

### `flowpkg install --registry <dir> [--stdlib <dir>]`
Resolves all direct and transitive dependencies from `Flow.pkg` against the registry index (and `stdlib/` when provided or present in the registry directory):
- Uses backtracking semver resolution (highest compatible version first, cycle & conflict detection)
- Verifies the SHA-256 checksum of every resolved package before touching `flow-vendor/` or `Flow.lock` (rejects tampered packages)
- Vendors verified sources into `flow-vendor/<name>/main.flow`
- Writes canonical `FlowLock 1` to `Flow.lock` so `flowpkg verify` and `flow run --modules --collections` work seamlessly

### `flowpkg search --registry <dir> [query]`
Lists packages in the registry index (and any direct `stdlib/` packages), optionally filtered by a case-insensitive substring match against package name or description.

### Example Workflow

```sh
# Publish a stdlib package (or custom module) into a local registry
flowpkg publish --registry ./my-registry --path ./stdlib/math

# Create a new Flow project and add a dependency
mkdir demo && cd demo
flowpkg init demo
flowpkg add math ^1.0.0
flowpkg install --registry ../my-registry

# Verify pinned sources and run with --modules --collections
flowpkg verify
flow run src/main.flow --modules --collections
```
