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

## Asynchronous task plans

Run `flow tasks stdlib/tasks/invoice.flowtasks --jobs 2` from the SDK or repository root. Parts and labor can run independently. The total program waits for both results and prints an invoice total of 127.5. The same command works with flowvm. A plan is a host configuration file. Ordinary Flow source and FlowB remain unchanged.

```text
FlowTasks 1
parts parts.flow
labor labor.flow
total total.flow parts labor
```

The header is required. Each following line contains a unique lowercase task name, a sibling .flow or .flowb filename and optionally a space-separated list of distinct earlier task names. Declaration order prevents cycles. Names start with a letter and allow lowercase ASCII letters, digits and hyphens, up to 64 characters. File stems allow ASCII letters, digits, hyphens and underscores. Use regular files in a trusted directory. Blank lines and full-line # comments after the header are ignored.

Each task gets a private VM. A task with no dependencies has empty input. Use the single input keyword `stdin` to give a task a private copy of standard input, read once to EOF. Otherwise the scheduler joins complete predecessor stdout streams in the order listed, including prompts and newlines. Use Ask to read these lines. Only outputs with no consumers appear on the terminal, in declaration order.

All programs are checked before the first task starts. The scheduler starts ready tasks as worker slots become available. A dependency wait consumes no worker. A failure cancels later work cooperatively and lets earlier declarations finish so error selection is deterministic. Task output is withheld on any failure. This is asynchronous scheduling of complete programs. Individual VM calls remain synchronous.

Limits are 1–8 concurrent workers, 16 tasks, a 64 KiB plan, 8 MiB combined program bytes, 4 MiB input and output per task and 16 MiB final output. --budget sets the step limit per task. --collections enables collections for every source in the plan. Per-VM memory limits apply independently.

## FlowIO host library

A task plan can request bounded UTF-8 file streams. The caller supplies each file path on the command line. The following example reads opening and received amounts from readings.txt, calculates their sum in report.flow and creates a report in the current directory. Run in a trusted, writable folder. If the SDK is installed elsewhere, use the corresponding paths to the plan and input file.

```sh
flow tasks stdlib/tasks/report.flowtasks --jobs 2 --read readings=stdlib/tasks/readings.txt --create report=closing.txt
```

The plan contains no user data paths.

```text
FlowTasks 1
readings FlowIO.read
summary report.flow readings
report FlowIO.create summary
```

The saved report includes both Ask prompts followed by `Closing balance: 55.25`. A second run with the same output path fails. Choose a new filename to keep both results. In PowerShell, quote the entire argument if the path includes spaces, for example `--create "report=March report.txt"`.

* Each FlowIO.read needs a matching --read grant, takes no task inputs and emits up to 4 MiB of valid UTF-8. The input must be a regular file. If the read has no consumers its contents go to stdout. Review the plan before granting sensitive input.
* FlowIO.create requires one or more earlier results and a matching --create grant. It accepts at most 4 MiB of UTF-8 and must be a terminal task. One destination is allowed per invocation. Duplicate, missing, mismatched and unused grants fail.
* Shell paths resolve relative to the launch directory. Only the caller chooses these paths. The host validates the plan and runs all tasks before creating an output file exclusively. An operating-system failure during writing can leave a partial file. A later stdout failure does not roll back a file.
* Use trusted plans and stable directories. The regular-file check does not defend against a concurrent filesystem change. These host controls do not sandbox the process. Standard Flow code retains its existing stream-only permissions.
