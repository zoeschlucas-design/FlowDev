# Flow Language Specification v0.1

**Project:** Flow programming language  
**Source extension:** `.flow`  
**Standard:** Flow 0.1, initial design baseline  
**Date:** December 22, 2026  
**Motto:** One meaning. Many expressions. Predictable results.

## 1. Purpose and scope

Flow is an independently specified, English-first general-purpose programming language. Its source code should be understandable to beginners while providing an extensible foundation for advanced programming.

This document specifies **the programming language only**. It is not a specification for FlowOS, a bootloader, physical processor, mobile operating system or device jailbreak. A compiler, interpreter, or bytecode runtime is a means of executing Flow programs, not an operating system.

The words MUST, MUST NOT, SHOULD, and MAY express requirements, recommendations, and options. Sections 2–12 describe the required initial language profile. Section 13 records future features without claiming that they work today. Sections 14–16 guide implementation and conformance. No compiler is supplied by this document.

### 1.1 Founding principles

1. Code reads like structured English; ordinary prose without a defined grammar is not executable.
2. The preferred text-output instruction is **Say**.
3. Multiple documented expressions may denote exactly the same operation.
4. The meaning of code is deterministic and does not depend on AI, remote services or statistical guessing.
5. Explicit intent wins over convenience. Ambiguous, unsafe or ill-typed instructions are rejected with helpful diagnostics.
6. Beginners do not need boilerplate, manual memory management or symbolic operators.
7. Advanced features must have formally defined behavior and a path to portable or native compilation.
8. Flow owns its vocabulary, grammar and execution semantics. A temporary implementation language is permitted; self-hosting is a long-term goal.

## 2. A first Flow program

```flow
Say "Welcome to Flow!"

Set account balance to 100
Increase account balance by ten

If account balance is at least 110
    Say "Your balance is " followed by account balance
Otherwise
    Say "Your balance has not reached 110"
End if
```

Expected output:

```text
Welcome to Flow!
Your balance is 110
```

A standalone sequence of instructions is a complete program. A main function, braces, semicolons and explicit final exit instruction are not needed.

## 3. Source text and lexical rules

- Source files MUST be valid UTF-8. An optional initial UTF-8 BOM is ignored. LF and CRLF are equivalent. A final newline is optional.
- One statement or block marker occupies one physical line in 0.1. Blank lines are ignored. Spaces and tabs outside strings separate words. Indentation is encouraged but has no semantic effect.
- Keywords and variable/function names are case-insensitive using ASCII lowercase normalization. Quoted text is case-sensitive and preserves spaces, capitalization and Unicode.
- A name consists of one or more ASCII words separated by horizontal whitespace; each word matches `[A-Za-z][A-Za-z0-9]*`. Whitespace within a name normalizes to one space. Examples: `name`, `account balance`, `worker 2` is invalid (use `worker2`), `total Pay` is equivalent to `total pay`.
- To prevent ambiguous parsing, every word used in a grammar terminal phrase in §5–6, and every spelled-number word in §7, is reserved and cannot occur within an unquoted name. Examples: `Say`, `is`, `to`, `and`, `five`. This intentionally conservative 0.1 rule may be relaxed in a backward-compatible extension.
- A comment begins with `#` outside a quoted string and extends to the end of the line. `#` inside a string is literal.
- An optional single terminal period is allowed after a complete statement or block marker. A decimal point in a number and periods inside strings are not terminal punctuation. Other punctuation is accepted only where the grammar explicitly requires it.
- Text is enclosed in double quotation marks. Supported escapes: `\"` (quote), `\\` (backslash), `\n` (newline), `\r` (carriage return), `\t` (tab). Invalid escapes, unclosed strings and raw line breaks within strings produce syntax errors.
- Parentheses group expressions; commas separate multiple function arguments or parameters. They do not terminate statements.
- Tokens MUST retain source spans (line and Unicode scalar column, both starting at 1). Normalization MUST preserve original spelling and location for diagnostics.

## 4. Flow Standard Vocabulary (FSV)

The vocabulary is a versioned registry of **sentence patterns**, not a free-form thesaurus. A synonym is valid only in its documented grammatical position. The compiler MUST accept all standard variants and normalize them to the same semantic operation. A canonical formatter SHOULD emit preferred phrases without changing program meaning.

| Operation | Preferred pattern | Equivalent forms in 0.1 |
|---|---|---|
| Text output | Say VALUE | Print VALUE; Display VALUE; Show VALUE |
| Assignment | Set NAME to VALUE | Let NAME be VALUE; Assign VALUE to NAME; Make NAME equal to VALUE; NAME is VALUE |
| Increase | Add VALUE to NAME | Increase NAME by VALUE; Increment NAME by VALUE |
| Decrease | Subtract VALUE from NAME | Decrease NAME by VALUE; Reduce NAME by VALUE |
| Multiply | Multiply NAME by VALUE | — |
| Divide | Divide NAME by VALUE | — |
| Conditional | If CONDITION | Provided that CONDITION |
| Alternative | Otherwise | Else |
| Fixed repetition | Repeat COUNT times | Loop COUNT times |
| Conditional repetition | While CONDITION | — |
| Function definition | Define NAME | Declare NAME (same signature) |
| Procedure invocation | Run NAME | Execute NAME; Perform NAME |
| Result | Return VALUE | Give back VALUE |
| Input | Ask "QUESTION" and save the answer as NAME | Prompt "QUESTION" and save the answer as NAME |
| Exit loop | Stop repeating | Break |
| Continue loop | Skip to next | Continue |
| End program | End program | Halt |

VALUE, NAME, CONDITION and COUNT are grammar placeholders, not literal words.

### Comparisons and expression vocabulary

| Semantic operation | Equivalent patterns |
|---|---|
| Equal | is; equals; is equal to; is the same as |
| Not equal | is not; does not equal; is not equal to |
| Greater | is greater than; is more than; exceeds |
| Less | is less than; is below |
| Greater or equal | is at least; is no less than |
| Less or equal | is at most; is no more than |
| Addition | plus; added to |
| Subtraction | minus |
| Multiplication | multiplied by; times |
| Division | divided by |
| Text concatenation | followed by |
| Logic | and; or; not |

`NAME is VALUE` is assignment only as a complete statement; inside an expression, `is` is comparison. Longer complete comparison phrases take precedence over shorter overlapping phrases. The word `times` is multiplication within an expression and the final delimiter in a fixed-repeat header. Recognize the complete pattern, not globally replaced words.

A recognized alternative has no execution-time performance penalty compared with its canonical expression. It MUST lower to the same normalized semantic representation (except for source locations). A programmer's variable or quoted text must never be rewritten as a synonym.

## 5. Statement grammar (normative)

The following EBNF uses quoted terminal phrases, `[ ]` for optional syntax, `{ }` for repetition, and `|` for alternatives. Terminal phrases are token sequences with case-insensitive matching. LINE indicates the end of one logical nonblank, noncomment line after optional terminal punctuation is removed.

```ebnf
program        = { topItem } EOF ;
topItem        = definition | statement ;
body           = { statement } ;
statement      = simple LINE | conditional | repeat | whileLoop ;
simple         = say | assignment | arithmeticUpdate | ask | invoke
               | return | "stop repeating" | "break"
               | "skip to next" | "continue"
               | "end program" | "halt" ;

say            = ("say" | "print" | "display" | "show") expression ;

assignment     = "set" name ["as" type] "to" expression
               | "let" name "be" expression
               | "assign" expression "to" name
               | "make" name "equal to" expression
               | name "is" expression ;

arithmeticUpdate = "add" expression "to" name
                 | ("increase" | "increment") name "by" expression
                 | "subtract" expression "from" name
                 | ("decrease" | "reduce") name "by" expression
                 | "multiply" name "by" expression
                 | "divide" name "by" expression ;

ask            = ("ask" | "prompt") textLiteral
                 "and save the answer as" name ["as" type] ;

conditional    = ("if" | "provided that") expression LINE body
                 { ("otherwise if" | "else if") expression LINE body }
                 [ ("otherwise" | "else") LINE body ]
                 "end if" LINE ;

repeat         = ("repeat" | "loop") expression "times" LINE body
                 "end repeat" LINE ;
whileLoop      = "while" expression LINE body "end while" LINE ;

definition     = ("define" | "declare") name
                 [ "with" parameter { ("," | "and") parameter } ]
                 [ "returning" type ] LINE body "end definition" LINE ;
parameter      = name "as" type ;
invoke         = ("run" | "execute" | "perform") name
                 [ "with" expression { "," expression } ] ;
return         = ("return" | "give back") [expression] ;
type           = ["a"] ("whole number" | "decimal" | "text" | "boolean"
                 | "nothing") ;
```

Keywords that consist of several words may contain any nonzero horizontal whitespace between those words. Definitions occur only at top level. Block terminators must match their openers; an alternative or terminator is not a standalone instruction. The parser must reject malformed or multiply interpretable statement structures; it must not execute a guessed parse.

## 6. Expression grammar and evaluation order

```ebnf
expression     = orExpr ;
orExpr         = andExpr { "or" andExpr } ;
andExpr        = notExpr { "and" notExpr } ;
notExpr        = "not" notExpr | comparison ;
comparison     = concatenation [ comparisonOp concatenation ] ;
concatenation  = sum { "followed by" sum } ;
sum            = product { ("plus" | "added to" | "minus") product } ;
product        = primary { ("multiplied by" | "times" | "divided by") primary } ;
primary        = literal | name | "(" expression ")" | functionResult ;
functionResult = "result of" name [ "with" "(" arguments ")" ] ;
arguments      = expression { "," expression } ;
literal        = number | textLiteral | "true" | "false" | "nothing" ;
comparisonOp   = "is" | "equals" | "is equal to" | "is the same as"
               | "is not" | "does not equal" | "is not equal to"
               | "is greater than" | "is more than" | "exceeds"
               | "is less than" | "is below"
               | "is at least" | "is no less than"
               | "is at most" | "is no more than" ;
```

Highest to lowest precedence: grouping/atoms, multiplication and division, addition and subtraction, concatenation, comparison, not, and, or. Repeated binary operators of equal precedence associate left-to-right. Chained comparisons are not allowed: use `age is at least 18 and age is at most 65`.

Operands evaluate left-to-right. And/or short-circuit: the right operand is not executed when the left determines the result. Non-Boolean values do not implicitly become Boolean. The `not` operation requires a Boolean.

Examples:

```flow
Say 2 plus 3 multiplied by 4
Say (2 plus 3) multiplied by 4
Say "Total: " followed by (2 plus 3)
```

Expected lines: `14`, `20`, `Total: 5`.

## 7. Data types, numbers and conversion

Flow is strongly typed with automatic inference. The 0.1 profile offers these types:

| Type | Representation and behavior |
|---|---|
| Whole number | Signed 64-bit integer; range -9223372036854775808 to 9223372036854775807 |
| Decimal | Exact base-ten value, signed 64-bit integer coefficient scaled by 10^-6; range -9223372036854.775808 to 9223372036854.775807 |
| Text | Immutable sequence of Unicode scalar values; equality is exact, no Unicode normalization |
| Boolean | Exactly true or false |
| Nothing | Sole value nothing; not automatically compatible with other types |

### 7.1 Numeric literals

Numeric whole-number literals contain digits, with optional leading minus sign, e.g. `42` or `-42`. Decimal literals contain digits before and after a decimal point and at most six fractional digits, e.g. `19.99`. Leading plus signs, exponents and digit separators are not part of 0.1.

Spelled whole numbers are accepted from zero through nine hundred ninety-nine. Recognize the longest valid number phrase; no hyphens or European/other language spellings are supported initially. Formal positive number construction:

- Unit: one, two, three, four, five, six, seven, eight, nine.
- Teen: ten, eleven, twelve, thirteen, fourteen, fifteen, sixteen, seventeen, eighteen, nineteen.
- Tens: twenty, thirty, forty, fifty, sixty, seventy, eighty, ninety, optionally followed by a unit.
- Nonzero subhundred: unit, teen, tens phrase.
- Hundreds: unit followed by hundred, optionally followed by a nonzero subhundred.
- Number: zero, nonzero subhundred, hundreds; optional prefix negative.

For example, `one hundred twenty five` = 125. The phrase `one hundred and five` is not accepted in 0.1 (and remains a Boolean operator); use `one hundred five` or 105. A bare `hundred` is invalid. All spelled words listed here (including negative and hundred) are reserved.

### 7.2 Arithmetic

- Plus, minus and multiplication require numeric operands. Whole-number pairs yield whole numbers. A mixed or decimal pair yields an exact Decimal.
- Division yields Decimal, including when both inputs are whole numbers. A zero divisor causes F3002. If the exact mathematical result cannot be represented in six decimal places, report F3004 rather than silently rounding.
- An out-of-range result produces F3001. Check the exact mathematical result, not just an intermediate machine operation; no wraparound. Decimal multiplication/division may need checked wider integer intermediates.
- Numeric comparisons compare exact mathematical values. Number-to-text equality or ordering is a type error. Equality and inequality also work on same-type Boolean, Text, and Nothing. Ordering is numeric-only in 0.1.
- Text concatenation `followed by` converts each operand to its canonical display text and produces Text. It is not numeric addition.
- Whole numbers implicitly convert to Decimal only when exactly representable, including in assignment, arguments and returns. Other cross-type conversions are not implicit.
- Decimal literals or operations requiring excess precision are rejected. Explicit rounding/conversion functions and configurable precision are future features.

### 7.3 Text display

Say writes the evaluated value followed by a newline. Whole numbers use ordinary base-ten digits; Decimal uses base-ten notation with trailing fractional zeros removed (and removes a now-unneeded decimal point); Boolean and Nothing render as lowercase `true`, `false`, `nothing`. Text is printed verbatim. Rendering is locale independent.

## 8. Variables, scope and initialization

The first assignment to a name creates a mutable variable, inferring its type from the expression unless a type is written. An annotation fixes the variable's type; further annotations must agree. A later assignment MUST produce that type or an allowed exact numeric widening. The definition `Set value to nothing` creates a Nothing-typed variable, not a dynamically typed variable. Nullable/optional types are deferred.

```flow
Set age to 28
Set account balance as a decimal to 100
Increase account balance by 19.99
Say account balance
```

Expected output: `119.99`.

Names live in the current top-level program or current function invocation. Blocks do not introduce a separate scope in 0.1. Variables introduced on different branches share a name and must agree in type. A variable may be read only if initialized on every path reaching that read. For example, assignment solely inside a loop that may not run is insufficient to initialize a variable after the loop. Compilers may use conservative definite-assignment analysis (intersect initialized names at control-flow joins; do not assume loops execute). RHS evaluation must complete before a destination is mutated.

Arithmetic update instructions require an already initialized target. They evaluate the amount once and behave exactly like assigning the corresponding arithmetic expression. Because division yields Decimal, `Divide` requires an initialized Decimal target; a Whole number target is a type error, not silently truncated. Use `Set quotient to value divided by divisor` to create a new Decimal.

## 9. Control flow and functions

### 9.1 Decisions and loops

If evaluates a Boolean condition. Exactly the first matching branch executes; otherwise executes only if no condition is true. A missing otherwise branch is allowed.

Repeat evaluates its count once on entry. A count must be a Whole number at least zero; zero executes no iterations and a negative count raises F3005. While reevaluates its Boolean condition before each iteration.

Stop repeating exits the innermost currently enclosing loop. Skip to next advances to its next iteration (reevaluating a while condition or consuming the next repeat iteration). Both are compile errors outside a loop; they cannot cross a function boundary. End program terminates the entire program successfully.

### 9.2 Reusable functions

Definitions are collected before executing the top-level program; defining a function does not execute its body. Duplicate names are errors. Functions and variables have separate namespaces; neither may use a reserved word.

```flow
Define greet with person as text
    Say "Hello, " followed by person
End definition

Define calculate total with price as decimal and quantity as whole number returning decimal
    Return price multiplied by quantity
End definition

Run greet with "Lucas"
Set total to result of calculate total with (19.99, 3)
Say total
```

Expected output:

```text
Hello, Lucas
59.97
```

A function without `returning` is a procedure. Run may call a procedure only. A procedure may end naturally or use Return without a value. A function with a declared return type must return a compatible value on every normal completion path and may be invoked as `result of ...`; it cannot be called via Run. Arguments are evaluated once, left-to-right, and must match parameter count/types, with the exact widening rule. Definitions are callable before their textual declaration and can call each other or themselves.

Each invocation creates fresh local variables and parameters. A function cannot directly read or modify top-level or caller variables. Arguments and returned values have value semantics; immutable text may be shared internally. Recursion is permitted subject to a documented resource limit. Return outside a definition is a compile error. No default arguments, overloading, closures or implicit parameter types in 0.1.

## 10. Input, safe execution and memory

```flow
Ask "What is your name?" and save the answer as name
Ask "How many hours did you work?" and save the answer as hours worked as a whole number
Say "Hello, " followed by name
Say hours worked multiplied by 19
```

Ask outputs the literal prompt plus newline, reads one input line, strips its line terminator, and assigns it to the named variable. Without a type annotation input is Text. Annotated Whole number and Decimal use the digit-based literal syntax; surrounding horizontal whitespace is ignored for numeric and Boolean input. Annotated Boolean accepts true/false case-insensitively; annotated Nothing is invalid. Invalid input raises F3006 and leaves the destination unchanged. End of input raises F3007. Input for existing destinations must obey assignment typing.

Standard execution permits only text I/O through host-provided streams and managed values. Flow 0.1 source has no built-in network, camera, raw memory or file-write capability. Host software is responsible for actual permission enforcement; a future source declaration cannot grant a permission by itself.

All values have defined lifetimes. Implementations automatically reclaim unreachable memory; the particular technique (ownership, reference counting, tracing, or another safe strategy) is not mandated. No exposed addresses, raw pointers, arbitrary host memory access, or manual free in this profile. Implementations must use checked array/stack accesses and handle resource exhaustion without corrupting the host. Embedded runtimes SHOULD support host cancellation and configurable limits on instructions, memory, call depth, text size, and input/output. They must document their limits; exceeding a limit produces F3008, not an undefined result.

## 11. Error behavior and diagnostics

There are three stages of failure: source parsing, semantic checking, and execution. A source file with a compile error does not execute any of its statements. Execution stops at the first uncaught runtime error; prior successful output remains visible. The next operation must not execute after failure. The initial language has no try/catch syntax; structured recovery is reserved for a later version.

Example:

```text
Flow error F2001 — incompatible types
example.flow:2:1
  Add "Hello" to age
You asked to add text to a whole number.
Use a number for arithmetic, or use "followed by" to combine text.
```

| ID | Meaning |
|---|---|
| F1001 | Invalid token, malformed literal or escape |
| F1002 | Unrecognized/malformed statement or expression |
| F1003 | Missing, unmatched or misplaced block marker |
| F1004 | Ambiguous syntax or reserved name |
| F2001 | Incompatible type, invalid comparison or annotation |
| F2002 | Unknown or not definitely initialized variable |
| F2003 | Invalid function name, argument count or signature |
| F2004 | Invalid return, missing return, invalid loop control |
| F3001 | Numeric overflow or literal out of range (at source validation when known) |
| F3002 | Division by zero |
| F3004 | Exact decimal precision unavailable |
| F3005 | Negative repeat count |
| F3006 | Invalid input |
| F3007 | End of input before answer |
| F3008 | Resource limit or host cancellation |
| F4001 | Invalid or unsupported compiled artifact |

Every diagnostic MUST include a stable code, plain-English explanation and location when source is available. Suggestions MAY propose nearby valid spellings or explain a supported syntax but MUST NOT silently change user code. Source excerpts MUST be correctly located. Implementations should distinguish warnings from errors.

## 12. Determinism, portability and compatibility

Given the same valid source and input, numeric semantics, evaluation order, type rules, output, and observable errors must agree across conforming implementations, subject to documented resource limits. The standard does not promise identical timing or host-specific stream failures.

- Vocabulary changes must be versioned. Existing valid programs must not silently acquire a different meaning.
- Canonical and synonym forms are equivalent semantic inputs. Conformance tests compare normalized typed representations or observable behavior, not necessarily raw bytes containing different source locations.
- Unknown syntax or unsupported profile features are rejected clearly.
- Source code is the portable interchange format in 0.1. Any compiled artifact must declare its compiler/format version and reject incompatible versions. The binary format is not frozen by this source-language document.
- Compiler implementation language, internal data structures, optimizer, native targets and bytecode opcodes are not source-language requirements.

## 13. Expansion roadmap (not implemented or required by 0.1)

The language direction agreed during design remains part of the roadmap. Each extension needs grammar, type rules, execution semantics and tests before becoming standard.

| Future facility | Direction / example (illustrative only) |
|---|---|
| Rich data | Characters, lists, records, maps, optional values, dates |
| Native units | `Set price to 19.99 dollars`, `Set duration to 30 seconds`, exact unit conversions and dimensional checking |
| Explicit low-level types | `Set counter as a 32-bit unsigned integer to 0`, bytes, addresses |
| Memory | `Allocate 4096 bytes of memory as buffer`, checked buffer access; separately authorized unsafe facilities |
| Error handling | `Try` / `If an error occurs` / `End try`; typed errors and cleanup |
| Libraries and modules | `Use mathematics`; explicit imports and namespacing |
| Collections | `Create a list called groceries containing` ... `End list` |
| Events, time and audio | `When the program starts`, `Every five seconds`, `Wait`, `Speak` |
| Storage and networking | Capability-checked APIs, explicit failure behavior |
| Permissions | Standard, authorized, and privileged/system capabilities enforced by the host, not by a declaration alone |
| Custom vocabulary | Scoped, versioned phrase aliases and hygienic custom patterns; no override of core syntax, no ambiguous expansion |
| Native targets | Platform-specific compiler backends and low-level/freestanding profile |
| Self-hosting | Rewrite enough of the compiler/runtime in Flow to rebuild its own compiler |

Future syntax such as `Teach Flow that "Announce" means "Say"` must be an explicit, deterministic compile-time vocabulary extension rather than an AI inference mechanism. Standard keywords remain canonical. The three proposed vocabulary layers are core, official extensions, and project/library-scoped custom vocabulary. No official alias is added until its grammar is unambiguous.

File conventions: `.flow` is the standard source extension. `.flowb` is reserved for a versioned portable compiler bytecode artifact, `.flowvoc` for vocabulary definitions, `.flowlib` for libraries, `.flowproj` for project configuration and `.flowpkg` for language packages. Their serialization formats require separate specifications. An operating-system image format is expressly out of scope.

## 14. Implementation architecture (guidance, not a source-language rule)

The recommended bootstrap implementation is Rust with its standard library and no mandatory third-party or online language-processing dependencies. This is a temporary engineering choice, not part of Flow's identity.

```text
.flow source
  -> Lexer (tokens with spans)
  -> Parser (FSV patterns + structural grammar)
  -> Canonical AST (one operation per meaning)
  -> Semantic checker (types, names, control flow)
  -> Typed IR (portable execution model)
  -> Interpreter OR bytecode compiler and verified VM
  -> Host I/O
```

Start with a deterministic, dependency-light interpreter over the typed IR. Add a portable stack or register VM and an independently documented, versioned instruction encoding only after source semantics pass conformance tests. The runtime is a language execution engine, not a full virtual computer. Native code generation and self-hosting come later.

Vocabulary lookup should use indexed keyword/phrase lookup or a trie. Avoid repeatedly parsing English during execution. Use parser-driven phrase recognition rather than globally replacing words in text. Do not embed AI as the lexer, parser, resolver or compiler.

Suggested command-line interface:

```text
flow run hello.flow
flow check hello.flow
flow format hello.flow
flow --version
```

First implement run/check/version; format may follow after parser normalization is stable. Accepting `flow hello.flow` as shorthand is recommended. Use exit status 0 for successful execution/check and nonzero for failure, with diagnostic output directed to stderr and program output to stdout.

Recommended repository layout for **the language**, not the operating system:

```text
flow/
  FLOW_SPEC.md
  vocabulary/
  compiler/
  runtime/
  examples/
  tests/
  README.md
  AGENTS.md
  PROJECT_STATE.md
```

Codex must use this specification as the source of truth; document and seek approval for substantive changes rather than silently choosing alternate grammar. The compiler may use Rust, but the language grammar, vocabulary, typed representation and runtime semantics must belong to Flow.

## 15. Conformance suite and release gates

A conforming Flow 0.1 implementation must pass positive, negative and equivalence tests across the required features.

| Test | Source or condition | Expected |
|---|---|---|
| F01 | Say "Hello, world!" | Hello, world! + newline |
| F02 | Each of Say / Print / Display / Show with "Hi" | Same normalized operation and output |
| F03 | Set total to 100; Increase total by ten; Say total (three lines) | 110 |
| F04 | F03 with Add 10 to total or Increment total by 10 | Identical behavior |
| F05 | Set total pay to 10; Say TOTAL PAY (two lines) | 10 |
| F06 | Say "Keep # and ." # comment | Keep # and . |
| F07 | Say 2 plus 3 multiplied by 4 | 14 |
| F08 | Say (2 plus 3) multiplied by 4 | 20 |
| F09 | Say 10 divided by 4 | 2.5 |
| F10 | Say 1 divided by 3 | F3004 |
| F11 | Say 9223372036854775807 plus 1 | F3001 |
| F12 | Say 1 divided by 0 | F3002 |
| F13 | Set age to 28; Add "5" to age (two lines) | F2001 before execution |
| F14 | Say missing variable | F2002 |
| F15 | If branch not taken; variable declared only in it; read after block | F2002 |
| F16 | Repeat zero times with Say "no" | No output |
| F17 | Repeat three times with Say "yes" | Three output lines |
| F18 | While loop with updates and Stop repeating | Correct termination |
| F19 | Say false and (1 divided by 0 is 0) | false, no division failure |
| F20 | Ask numeric input; provide nonnumeric string | F3006 |
| F21 | Ask text input; EOF | F3007 |
| F22 | Greet and calculate total example in §9 | Hello, Lucas / 59.97 |
| F23 | Call function with wrong arity or wrong type | F2003 or F2001 |
| F24 | Function with no possible return for one normal path | F2004 |
| F25 | Unclosed If / unmatched End repeat | F1003 |
| F26 | `Increse balance by 10` | F1002; no silent correction |
| F27 | Unbounded loop with an execution budget | F3008 or documented host cancellation |
| F28 | Source containing unsupported file or network instruction | Clear F1002; no host access |
| F29 | Empty or comment-only program | Successful exit, no output |
| F30 | SAY "Case is Preserved". | Case is Preserved |

Semicolons in this test table separate descriptions of *distinct lines*, not legal source syntax. Test full output including newlines, exit status, diagnostics, source spans, and failure isolation. Additional tests must cover actual else-if execution, nested block matching, continue semantics, recursion limits, decimal overflow/range, written-number boundaries, exact widening, name conflicts, UTF-8 and malicious/malformed input.

Release is not complete until all mandatory syntax and semantic requirements have executable tests; dependencies are documented; examples execute; the CLI runs in the supported development environments; no unsupported feature is represented as implemented; and known limitations are recorded.

## 16. Initial build sequence for Codex

1. Save this document as FLOW_SPEC.md and add an AGENTS.md explaining that it is authoritative.
2. Encode the FSV and grammar; create tokenizer and parser with source spans.
3. Implement semantic validation and a canonical typed representation.
4. Execute Say, assignment, integers, decimals, text and comparison.
5. Add short-circuit logic, conditionals, repetition and loop control.
6. Add typed input, top-level function definitions, invocation and return.
7. Complete diagnostics, managed execution limits and automated conformance coverage.
8. Test CLI commands and examples; publish a versioned initial language release only when gates pass.
9. Separately propose and document the bytecode encoding, extension profiles, native compilation and self-hosting stages.

For every change: read the specification and project instructions, implement minimally, add tests, run tests, report results and update project state. Do not build an OS, mobile app, or graphical environment as part of the initial language implementation.

### Decisions introduced by this baseline

This document gives precise initial defaults where prior design discussions established direction but not exact behavior: a line-oriented grammar, ASCII case-insensitive names with Unicode text, reserved-word boundaries, signed 64-bit whole numbers and six-place exact decimals, typed function signatures, strict initialization, safe managed execution, and a deliberately limited initial vocabulary. Explicit rounding, money/units, manual memory, unrestricted custom syntax, and structured error recovery are postponed until their semantics can be fully specified. These are initial design choices, open to Lucas's review; none are claims about an existing implementation.

**End of Flow Language Specification v0.1.**
