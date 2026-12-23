# Source libraries for Flow 0.1

Run these commands from the project root or the extracted SDK folder with Flow on PATH. Each output filename must be new.

```sh
flow compose stdlib/demos/gauge.flow stdlib/FlowCore.flow -o gauge.flow
flow gauge.flow
flow compose stdlib/demos/trajectory.flow stdlib/FlowPhysics.flow -o trajectory.flow
flow build trajectory.flow
flowvm trajectory.flowb
flow --collections compose stdlib/demos/statistics.flow stdlib/FlowCore.flow stdlib/FlowMath.flow -o statistics.flow
flow --collections statistics.flow
```

The first argument is the application. Supply 1 to 128 definition-only .flow libraries in explicit order. The compiler parses each input, appends the libraries after the application with newline boundaries, checks the entire program and writes ordinary Flow source. The combined size limit is 8 MiB. All names share one scope and duplicate definitions fail. The resulting file works without the original files. Semantic errors point into the combined text. No module syntax, namespace, automatic lookup, new runtime permission or hidden dependency is introduced. Library-dependent demo fragments need composition before running or checking in an editor.

## FlowCore

Whole-number functions `core minimum` and `core maximum` accept two values. `core clamp` and `core contains` accept a sample followed by two inclusive endpoints in either order. The gauge demo prints false and 100 for a reading of 125.

## FlowMath

Include FlowCore and use the collections profile. Pass a list of whole numbers to `math total`, `math mean` or `math spread`. The demo prints 18, 4.5 and 11. Empty lists have zero total and spread. An empty mean reports F3002. Checked intermediates can overflow (F3001) and means requiring rounding report F3004.

## FlowPhysics

Use consistent units and Decimal arguments. For constant acceleration in one dimension, `physics velocity` and `physics displacement` take initial signed velocity, acceleration and elapsed time. `physics position` accepts the initial coordinate before these three arguments. `physics kinetic energy` takes mass and speed. The caller supplies physically meaningful inputs. Flow checks each arithmetic step, including precision. The trajectory demo assumes no drag or ground contact and prints height, velocity and kinetic energy for a two-kilogram object over three seconds.

## Generic algorithms

A .flowtemplate is a build input. Specialize the FlowSequence template for text and compose it with a caller. Run from the SDK folder with Flow on PATH.

```sh
flow --collections specialize stdlib/FlowSequence.flowtemplate element=text -o sequence.flow
flow --collections compose stdlib/demos/reverse.flow sequence.flow -o reverse.flow
flow --collections reverse.flow
```

The demo prints Jo, Lucas and Ada on separate lines. The template defines `reversed`, which returns a new list, and `choose`, which selects between two values of the same type. Both arguments are evaluated before the call. Use the standard If instruction for lazy alternatives.

Bind one to sixteen case-insensitive scalar parameters with name=value arguments. Names start with an ASCII letter, contain only ASCII letters and digits, have at most 64 characters and exclude reserved words. Values are whole (short for whole number), decimal, text, boolean or nothing. The parser recognizes bindings only where types are expected. Comments, string literals and ordinary identifiers keep their spelling. Collections syntax still needs --collections. The compiler checks the concrete types, emits ordinary source, checks it again and compares the typed instructions before creating a new file. Missing, unused or repeated bindings fail. This preview supports explicit build-time specialization. Type inference across calls, overloads and namespaces are outside the preview.

## Parallel records

In PowerShell try the following from the SDK folder.

```powershell
3, -4, 5 | flow parallel stdlib/demos/squares.flow --jobs 3
```

On Linux or macOS use `printf '3\n-4\n5\n' | flow parallel stdlib/demos/squares.flow --jobs 3`. For portable bytecode build the program once and pipe records to `flowvm parallel squares.flowb --jobs 3`. The squares demo prints an Input prompt and result per record. The results appear in input order as 9, 16 and 25.

The command waits for end of input. Every line, including a blank line, starts one isolated execution. Empty input starts none. Ask reads from that line alone. A second Ask encounters end of input. The compiler checks the program once. Workers share immutable instructions and have separate variables, lists, execution budgets and output buffers. Choose 1 to 8 CPU workers. Records are assigned round robin. The first failing record in input order reports its position and discards that record's output and all later results. Earlier completed records remain visible. Cancellation is cooperative.

Limits are 8 MiB of input, 4,096 records, 16 MiB of combined output, and the usual per-run limits including 4 MiB output and the chosen --budget. Multiple workers can use more memory. No shared mutable state, asynchronous language syntax or cross-machine execution is provided.
