# Golden output fixtures

Each .stdout file contains the expected UTF-8 standard output for the matching examples/<name>.flow file on successful execution with no input. They are hand-authored expectations, not captured runtime output. Once the compiler exists, implement integration tests that execute these examples, compare exact outputs, and check exit status 0 and empty diagnostic output. See FLOW_SPEC.md §15 for the complete conformance scope.
