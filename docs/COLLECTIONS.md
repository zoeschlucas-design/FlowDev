# Collections profile 1

This approved preview is opt-in. The Flow 0.1 grammar and reserved words remain unchanged by default. Select `--collections` for source checking, building or running, or enable `flow.collections` in VS Code.

```flow
Set names to list of text ("Ada", "Jo")
Set original names to names
Append "Lee" to names
Say length of names
Say length of original names
Say item 3 of names
```

Output is 3, 2 and Lee on separate lines. Assignment and function arguments retain independent values. A shared list is copied on first mutation.

## Grammar added to this profile

```ebnf
elementType = "whole number" | "decimal" | "text" | "boolean" | "nothing" ;
listType    = ["a"] "list of" elementType ;
literalList = "list of" elementType "(" [expression {"," expression}] ")" ;
append      = "append" expression "to" name ;
access      = "item" expression "of" name | "length of" name ;
```

The profile reserves list, append, item and length. Existing annotations, parameters and return types can use listType. Lists are homogeneous. Whole elements can widen exactly to Decimal. The empty constructor retains its element type. Indices and lengths are Whole numbers. Index one selects the first element. F3009 stops execution for an index outside 1 through the current length. Construction evaluates elements left to right. Append completes evaluation and type conversion before changing the destination. Allocation counts new elements and copied elements against a cumulative one million slots per run (F3008).

The first profile excludes nested lists, comparisons of lists, whole-list display, list input and arbitrary mutation. Use item or length for scalar operations. No modules, implicit conversions or additional host permissions are introduced.
