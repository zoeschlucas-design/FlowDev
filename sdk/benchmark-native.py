"""Process-level comparison including startup on x86-64 native hosts."""
from pathlib import Path
from statistics import median
import os
import platform
import subprocess
import tempfile
import time

target = {"Linux": "linux-x64", "Windows": "windows-x64"}.get(platform.system())
if not target or platform.machine().lower() not in ("amd64", "x86_64"):
    print("No native benchmark for this host")
    raise SystemExit(0)
bin_dir = Path("target/release").resolve()
ext = ".exe" if os.name == "nt" else ""
flow = bin_dir / ("flow" + ext)
vm = bin_dir / ("flowvm" + ext)
def benchmark(tmp, source):
    base = Path(tmp)
    src, image, app = base/"loop.flow", base/"loop.flowb", base/("loop"+ext)
    src.write_bytes(source)
    subprocess.run([flow, "build", src], check=True)
    subprocess.run([flow, "native", target, src, "-o", app], check=True)
    baseline=base/("baseline"+ext)
    subprocess.run([flow, "native", target, src, "-o", baseline,"--no-opt"],check=True)
    samples = {"source": [], "bytecode": [], "unoptimized": [], "native": []}
    for _ in range(11):
        for name, cmd in zip(samples, [[flow,src],[vm,image],[baseline],[app]]):
            start = time.perf_counter_ns()
            result = subprocess.run(cmd, check=True, capture_output=True, timeout=10)
            samples[name].append((time.perf_counter_ns()-start)/1e6)
            if result.stdout != b"100000\n" or result.stderr:
                raise RuntimeError(name)
    for name,times in samples.items():
        print(f"{name} median {median(times):.3f} ms")
    print("Native bytes",app.stat().st_size,"unoptimized",baseline.stat().st_size)

for label, source in [
    ("integer loop", b"total is 0\nRepeat 100000 times\nAdd 1 to total\nEnd repeat\nSay total\n"),
    ("10000 function calls", b"""total is 0
Repeat 10000 times
Set total to result of advance with (total)
End repeat
Say total
Define advance with x as whole number returning whole number
Return x plus 10
End definition
"""),
]:
    print(label)
    with tempfile.TemporaryDirectory() as tmp:
        benchmark(tmp, source)
