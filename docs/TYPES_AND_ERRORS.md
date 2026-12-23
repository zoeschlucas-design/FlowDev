# Flow Custom Types, Collections, and Structured Errors

This document specifies Flow's Phase 2B language extensions: **records**, **choices (enums)**, **maps**, **nested lists**, and **structured error handling**.

All Phase 2B constructs preserve Flow's founding principles: plain-English grammar, deterministic value semantics (copy-on-write on mutation), static type checking, bounded resource usage, and full compatibility with Flow 0.1 programs and `FLOWB` v1/v2 images.

---

## 1. Records

Records define named product types with statically typed fields. Record definitions appear at top level.

### Syntax

```flow
Define record Point
    x is a whole number
    y is a whole number
End record

Set p to new Point (x is 3, y is 4)
Say field x of p
Set field x of p to 10
Say p
```

- **Definition:** `Define record <Name>` followed by `<field> is [a] <type>` lines and `End record`.
- **Construction:** `new <Name> (<field> is <expr>, ...)`. Every declared field must be supplied exactly once (in any order). Empty records use `new <Name> ()`.
- **Field read:** `field <field> of <expr>`. Supports chaining (e.g., `field x of field origin of rect`).
- **Field update:** `Set field <field> of <variable> to <expr>`. Preserves value semantics (copy-on-write when shared).
- **Equality & Display:** Records of the same type support `is` / `is not` structural equality and `Say` display (e.g., `point(x: 10, y: 4)`).
- **Functions & Collections:** Record types can be used anywhere a Flow type is expected: parameters, return types, other records, lists, and map values. Direct recursive record cycles are rejected statically (`F2001`).

---

## 2. Choices (Enums)

Choices define closed tagged enumerations with named variants. Choice definitions appear at top level.

### Syntax

```flow
Define choice Status
    Pending
    Active
    Closed
End choice

Set state to choice Status of Active

If state is choice Status of Active
    Say "running"
End if

Match state
    When Pending
        Say "waiting"
    When Active
        Say "running"
    Otherwise
        Say "done"
End match
```

- **Definition:** `Define choice <Name>` followed by one or more variant names and `End choice`.
- **Construction:** `choice <Name> of <Variant>`.
- **Comparison:** `is` and `is not` compare values of the same choice type.
- **Branching (`Match`):** `Match <expr>` with `When <Variant>` arms, an optional final `Otherwise` arm, and `End match`. The checker validates every variant, rejects duplicates, and performs definite-assignment analysis when all variants are covered or `Otherwise` is present.
- **Map Keys:** Choice values are ordered and can be used as map keys.

---

## 3. Maps

Maps are statically typed, deterministically ordered key-value collections backed by `BTreeMap`.

### Syntax

```flow
Set scores to map of text to whole number ("Ada" to 10, "Jo" to 20)
Set entry "Lee" of scores to 30
Say entry "Ada" of scores
Say has entry "Jo" of scores
Say count of scores
Remove entry "Jo" from scores
Say scores
```

- **Type:** `[a] map of <KeyType> to <ValueType>`.
- **Allowed key types:** `whole number`, `decimal`, `text`, `boolean`, and `choice` types.
- **Value types:** Any Flow type (including records, choices, lists, and nested maps).
- **Construction:** `map of <KeyType> to <ValueType> (<key> to <value>, ...)` or `map of <KeyType> to <ValueType> ()`.
- **Lookup:** `entry <key> of <map>`. Missing keys raise runtime error `F3010` (catchable with `Try`).
- **Membership:** `has entry <key> of <map>` returns a `boolean`.
- **Insert / Update:** `Set entry <key> of <variable> to <value>` (copy-on-write, counted against the 1,000,000 element allocation budget `F3008`).
- **Remove:** `Remove entry <key> from <variable>`.
- **Count:** `count of <map>` (also works on lists) returns a `whole number`.
- **Display & Equality:** Deterministic key-sorted display (e.g., `{Ada: 10, Lee: 30}`) and structural `is` / `is not` equality.

---

## 4. Nested Lists

With `--collections`, lists can contain any Flow type — including nested lists, records, choices, maps, and errors:

```flow
Set row1 to list of whole number (1, 2)
Set row2 to list of whole number (3, 4)
Set grid to list of list of whole number (row1, row2)
Say item 2 of item 1 of grid
Say length of item 2 of grid
```

- `item <index> of <expr>` and `length of <expr>` accept any list-typed expression, enabling direct nested indexing like `item 2 of item 1 of grid`.
- Type nesting is bounded to 16 levels (`F3008`).

---

## 5. Structured Error Handling

Flow provides explicit structured error raising and catching with the built-in `error` type.

### Syntax

```flow
Define divide safe with a as whole number, b as whole number returning decimal
    If b is 0
        Fail with code "E_DIV_ZERO" and message "Cannot divide by zero"
    End if
    Return a divided by b
End definition

Try
    Set q to result of divide safe with (10, 0)
    Say q
On error as err
    Say field code of err
    Say field message of err
End try
```

- **Raising errors:** `Fail with code <text_expr> and message <text_expr>`. Uncaught failures stop execution with Flow error `F3011` (`Flow error F3011 — [<code>] <message>`).
- **Catching errors:** `Try` ... `On error as <name>` ... `End try`.
  - `<name>` has type `error` inside the `On error` block and exposes `field code of <name>` (`text`) and `field message of <name>` (`text`).
  - Catches explicit `Fail` errors as well as recoverable runtime errors (`F3001` overflow, `F3002` division by zero, `F3004` decimal precision, `F3005` negative repeat, `F3006`/`F3007` input errors, `F3009` list bounds, `F3010` missing map key), setting `code` to `"F3002"` etc.
  - Safety/resource limits (`F3008`) and `End program`/`Halt` are never caught by `Try`.
- **Static checking:** Definite assignment requires any variable read after `End try` to be initialized on all falling-through paths (both `Try` and `On error`, or before `Try`).

---

## 6. Bytecode & Formatting

- **Formatter:** `flow format` formats all Phase 2B constructs canonically and verifies semantic equivalence via normalized bytecode comparison.
- **Bytecode:** Programs using only Flow 0.1 features emit `FLOWB` v1 (`FLOWB\x01\x00\x01`), flat lists emit v2 (`FLOWB\x02\x00\x01`), and programs using Phase 2B features emit `FLOWB` v3 (`FLOWB\x03\x00\x01`). `flowvm` and `flow disassemble` support v1, v2, and v3 images seamlessly.
