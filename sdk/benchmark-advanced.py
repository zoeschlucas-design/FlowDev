"""Process-level release benchmarks. Includes startup, compilation and I/O."""
from pathlib import Path
from statistics import median
import os
import subprocess
import tempfile
import time

compiler = Path("target/release") / ("flow.exe" if os.name == "nt" else "flow")


def measure(label, invocation, data, expected):
    samples = []
    for index in range(7):
        command = [compiler, *invocation(index)]
        start = time.perf_counter_ns()
        result = subprocess.run(command, input=data, capture_output=True, check=True, timeout=30)
        samples.append((time.perf_counter_ns() - start) / 1e6)
        if result.stdout != expected or result.stderr:
            raise RuntimeError(label)
    print(f"{label} median {median(samples):.3f} ms")


with tempfile.TemporaryDirectory() as tmp:
    base = Path(tmp)
    measure("Specialize", lambda i: [
        "--collections", "specialize", "stdlib/FlowSequence.flowtemplate",
        "element=text", "-o", base / f"seq{i}.flow"
    ], b"", b"")
    images = [(base / f"seq{i}.flow").read_bytes() for i in range(7)]
    if not images[0] or len(set(images)) != 1:
        raise RuntimeError("Non-deterministic specialization")
    program = base / "work.flow"
    program.write_bytes(b'Ask "N" and save the answer as n as whole number\n'
                        b'total is 0\nRepeat 10000 times\nAdd n to total\nEnd repeat\nSay total\n')
    data = "".join(f"{i}\n" for i in range(32)).encode()
    expected = "".join(f"N\n{i * 10000}\n" for i in range(32)).encode()
    for workers in ("1", "4"):
        measure(f"Parallel jobs={workers}", lambda _: [
            "parallel", program, "--jobs", workers
        ], data, expected)

    measure("Invoice DAG", lambda _: [
        "tasks", "stdlib/tasks/invoice.flowtasks", "--jobs", "2"
    ], b"", b"Parts\nLabor\nInvoice total: 127.5\n")

    measure("FlowIO report", lambda i: [
        "tasks", "stdlib/tasks/report.flowtasks", "--jobs", "2",
        "--read", "readings=stdlib/tasks/readings.txt", "--create", f"report={base / f'report{i}.txt'}"
    ], b"", b"")
    for i in range(7):
        if (base / f"report{i}.txt").read_bytes() != b"Opening balance\nAmount received\nClosing balance: 55.25\n":
            raise RuntimeError("FlowIO output mismatch")
