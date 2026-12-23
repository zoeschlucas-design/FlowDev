# FlowB structured bytecode, compatibility contract for formats 1 and 2

FlowVM loads a stream of structured instructions, checks types and control flow, and interprets decoded nodes. Source and bytecode share the VM, numeric operations and resource counters. No original source, host code, machine pointers, jumps into arbitrary offsets, or dynamic imports are stored. Disassembly offsets identify the start of each instruction record.

## Compatibility contract

The Flow 0.1 image layouts below are fixed. Writers preserve field order, opcode numbers, operand widths, position units and type tags. Compatible readers must accept valid earlier 0.1 images of both formats and preserve their observable behavior. Format 2 includes the format 1 instruction set. There is no implicit upgrade or downgrade. A new encoding, incompatible semantics or different validation envelope needs a new version and separate tests. Reject unknown headers before execution. Compatibility covers well-formed producer output. It never requires accepting malformed input. Source language evolution and the stability of the opt-in collections syntax are separate decisions.

The 0.1 image symbol exclusions are pinned in vocabulary/flowb-0.1.txt. Do not derive these from a future source vocabulary. The four image fixtures in tests/images are immutable compatibility inputs. CI loads them without source, checks exact output and requires a byte-identical rebuild for their source fixtures. Add new vectors alongside them. Never regenerate an existing vector to silence a regression.

## Encoding

An image starts with ASCII FLOWB, one format byte 01, then compiler compatibility bytes 00 01 for Flow 0.1. All numbers are little-endian. Counts and source coordinates are u32. Strings use a byte count then UTF-8. Names are normalized lowercase ASCII words separated by single spaces. A position is line and scalar column, both one-based. Each instruction or expression starts with a position followed by its single-byte opcode. Opcodes below are decimal.

The header is followed by a definition count, definition records, then a top-level block. Each definition stores position, name, result type, parameter count, name/type pairs and body block. A block stores a statement count and its statement records. Types are 0 (procedure result only), 1 whole, 2 decimal, 3 text, 4 boolean, 5 nothing.

| Statement | Payload |
|---|---|
| 32 SAY | expression |
| 33 STORE | name, destination type, expression |
| 34 ASK | prompt string, name, type |
| 35 IF | arm count, then a flag per arm (1 followed by condition, or 0 for final else) and its block |
| 36 REPEAT, 37 WHILE | expression, block |
| 38 RUN | name, argument count, expressions |
| 39 RETURN_VALUE | expression |
| 40 RETURN, 41 BREAK, 42 CONTINUE, 43 HALT | empty |

Expressions use prefix order. Opcodes 1 and 2 carry signed i64 whole or decimal coefficients (six fractional places for decimal). Opcode 3 carries a string, 4 is true, 5 false and 6 nothing. Opcode 7 reads a name. Opcode 8 invokes a named function with a counted argument list. Opcodes 16–29 in order are Or, And, Not, Eq, Ne, Gt, Lt, Ge, Le, Concat, Plus, Minus, Times, Divide. Not has one operand, others have two. Evaluation is left to right with Boolean short circuit.

## Validation

The loader rejects unsupported versions, truncation, unknown tags, invalid names, invalid UTF-8, illegal branch placement, duplicate definitions and parameters, trailing data and semantic errors with F4001. It rechecks every definition before executing the first instruction. Bounds include 32 MiB per image, 500,000 position records, 256 nested expression edges, 64 block levels, 256 arguments or parameters per list, 1 MiB per text value. Runtime F300x errors retain the original location without a source excerpt. This validation establishes structural validity, not authenticity. A changed literal may be another valid image.

## Collections format 2

Images containing list operations or list types use format byte 02. This explicitly selects the collections instruction set at load time. Format 1 rejects those tags. Types 6–10 correspond to lists of the five scalar types in order. Expression 9 takes a scalar type and counted element expressions, 10 takes index then list expressions, 11 takes a list or text expression (element count or UTF-8 byte length), and 12 takes a 1-based whole index then a text expression (UTF-8 byte 0..255). Statement 44 stores a destination name then an append value expression. All are checked before execution.
