"""Build a clean SDK ZIP. Only build machines require Python."""
from pathlib import Path
import argparse
import hashlib
import shutil
import subprocess
import tempfile
from zipfile import ZipFile, ZIP_DEFLATED
from verify import verify_archive

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("--target", help="Rust target triple for a cross build")
parser.add_argument("--verify", action="store_true", help="Run native fixture checks")
args = parser.parse_args()
target = args.target or subprocess.check_output(["rustc", "-vV"], text=True).split("host: ")[1].splitlines()[0]
if not all(c.isalnum() or c in "-_" for c in target):
    parser.error("invalid target")
suffix = ".exe" if "windows" in target else ""
release = root / "target" / (args.target or "") / "release"
out = root / "target/sdk"
stage = out / target / "Flow"
if stage.exists():
    shutil.rmtree(stage)
(stage / "bin").mkdir(parents=True)
for name in ["flow", "flowvm", "flowpkg"]:
    dest = stage / "bin" / (name + suffix)
    shutil.copy2(release / dest.name, dest)
    dest.chmod(0o755)
for name in ["README.md", "FLOW_SPEC.md", "PROJECT_STATE.md", "sdk/INSTALL.md", "docs/FLOWB.md", "docs/COLLECTIONS.md", "docs/PACKAGES.md", "docs/NATIVE.md", "docs/WASM.md", "sdk/wasm-runner.html", "FLOW_VISION.md", "FLOW_CAPABILITIES.md"]:
    shutil.copy2(root / name, stage)
shutil.copytree(root / "stdlib", stage / "stdlib")
shutil.copytree(root / "examples", stage / "examples")
(stage / "tools").mkdir()
shutil.copy2(root / "tools/select-version.flow", stage / "tools")
editor = root / "editors/vscode"
(stage / "editor").mkdir()
vsix = editor / "flow-language-0.1.0.vsix"
shutil.copy2(vsix, stage / "editor")
shutil.copy2(editor / "README.md", stage / "editor")
with ZipFile(vsix) as archive:
    for name in ["server.js", "ThirdPartyNotices.txt", "fsv.tsv"]:
        data = archive.read("extension/dist/" + name)
        (stage / "editor" / name).write_bytes(data)
if not suffix:
    shutil.copy2(root / "sdk/install.sh", stage)
    (stage / "install.sh").chmod(0o755)
else:
    shutil.copy2(root / "sdk/path.ps1", stage)
files = sorted(p for p in stage.rglob("*") if p.is_file())
manifest = stage / "SHA256SUMS"
manifest.write_text("".join(hashlib.sha256(p.read_bytes()).hexdigest()+"  "+p.relative_to(stage).as_posix()+"\n" for p in files), encoding="utf8")
bundle = out / ("Flow-0.1-dev-" + target + ".zip")
with ZipFile(bundle, "w", ZIP_DEFLATED) as archive:
    for item in files + [manifest]:
        archive.write(item, item.relative_to(stage.parent))
with ZipFile(bundle) as archive:
    if archive.testzip():
        raise SystemExit("archive integrity check failed")
if args.verify:
    verify_archive(bundle)
    for exe in (stage / "bin").iterdir():
        subprocess.run([exe, "--version"], check=True)
        if exe.stem == "flowpkg":
            continue
        for src in sorted((stage / "examples").glob("*.flow")):
            actual = subprocess.run([exe, src], capture_output=True, check=True, timeout=10)
            expected = (root / "tests/fixtures" / (src.stem+".stdout")).read_bytes()
            if actual.stdout != expected or actual.stderr:
                raise SystemExit(f"{exe} failed {src}")
    with tempfile.TemporaryDirectory() as temp:
        for src in sorted((stage / "examples").glob("*.flow")):
            artifact = Path(temp) / (src.stem + ".flowb")
            subprocess.run([stage / "bin" / ("flow" + suffix), "build", src, "-o", artifact], check=True)
            actual = subprocess.run([stage / "bin" / ("flowvm" + suffix), artifact], check=True, capture_output=True)
            if actual.stdout != (root / "tests/fixtures" / (src.stem+".stdout")).read_bytes() or actual.stderr:
                raise SystemExit(f"FlowVM failed {src}")
    print("All SDK source and bytecode example outputs matched")
print(bundle)
