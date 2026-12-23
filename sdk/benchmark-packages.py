"""Time complete local CLI invocations, including process startup."""
from pathlib import Path
from statistics import median
import subprocess
import tempfile
import time
import os

exe = Path("target/release/flowpkg" + (".exe" if os.name == "nt" else "")).resolve()
samples = {"lock": [], "install": [], "restore": [], "verify": []}
with tempfile.TemporaryDirectory() as temp:
    for i in range(11):
        work = Path(temp) / str(i)
        for j in range(25):
            folder = work / "packages" / f"pkg{j}" / "1.0.0"
            folder.mkdir(parents=True)
            deps = "" if j == 24 else f"pkg{j+1} ^1.0.0\n"
            (folder / "Flow.pkg").write_text(deps)
            (folder / "main.flow").write_text(f"Say {j}\n")
        (work / "Flow.pkg").write_text("pkg0 1.0.0\n")
        for action, args in [
            ("lock", ["lock"]), ("install", ["install", "--locked"]),
            ("restore", ["install", "--from-lock"]), ("verify", ["verify"])
        ]:
            if action == "restore":
                (work / "flow-vendor").rename(work / "first")
                (work / "packages").rename(work / "unavailable")
            start = time.perf_counter_ns()
            subprocess.run([exe, *args], check=True, cwd=work, stdout=subprocess.DEVNULL)
            samples[action].append((time.perf_counter_ns() - start) / 1e6)
        assert len(list((work / "flow-vendor").glob("*/main.flow"))) == 25
for action, times in samples.items():
    print(f"{action} 25 packages median {median(times):.2f} ms")
