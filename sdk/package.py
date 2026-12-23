"""Build a reproducible, clean SDK ZIP. Only build machines require Python."""
from datetime import datetime, timezone
from pathlib import Path
import argparse
import hashlib
import os
import shutil
import subprocess
import tempfile
from zipfile import ZipFile, ZipInfo, ZIP_DEFLATED
from sign import sign_file, write_manifest
from verify import verify_archive

FIXED_ZIP_TIME = (2026, 1, 1, 0, 0, 0)


def deterministic_zip_time() -> tuple[int, int, int, int, int, int]:
    epoch = os.environ.get("SOURCE_DATE_EPOCH")
    if not epoch:
        return FIXED_ZIP_TIME
    dt = datetime.fromtimestamp(int(epoch), tz=timezone.utc)
    return (max(dt.year, 1980), dt.month, dt.day, dt.hour, dt.minute, dt.second)


def add_reproducible(archive: ZipFile, item: Path, arcname: str, is_exec: bool, dt: tuple[int, int, int, int, int, int]) -> None:
    info = ZipInfo(filename=arcname, date_time=dt)
    info.compress_type = ZIP_DEFLATED
    info.create_system = 3  # Unix permissions
    mode = 0o100755 if is_exec else 0o100644
    info.external_attr = mode << 16
    archive.writestr(info, item.read_bytes(), compress_type=ZIP_DEFLATED)


root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("--target", help="Rust target triple for a cross build")
parser.add_argument("--verify", action="store_true", help="Run native fixture checks")
parser.add_argument("--sign", action="store_true", help="Sign SHA256SUMS and bundle with FLOW_SIGNING_KEY")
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
shutil.copytree(root / "sdk/icons", stage / "icons")
for name in [
    "LICENSE",
    "README.md",
    "FLOW_SPEC.md",
    "PROJECT_STATE.md",
    "sdk/INSTALL.md",
    "docs/FLOWB.md",
    "docs/COLLECTIONS.md",
    "docs/PACKAGES.md",
    "docs/NATIVE.md",
    "docs/TARGETS.md",
    "docs/FFI_AND_MEMORY.md",
    "docs/WASM.md",
    "docs/SELF_HOSTING.md",
    "docs/INDEPENDENCE.md",
    "sdk/wasm-runner.html",
    "FLOW_VISION.md",
    "FLOW_CAPABILITIES.md",
]:
    shutil.copy2(root / name, stage)
shutil.copytree(root / "stdlib", stage / "stdlib")
shutil.copytree(root / "examples", stage / "examples")
shutil.copytree(root / "compiler", stage / "compiler")
(stage / "tools").mkdir()
shutil.copy2(root / "tools/select-version.flow", stage / "tools")
shutil.copy2(root / "tools/flowpkg.flow", stage / "tools")
editor = root / "editors/vscode"
(stage / "editor").mkdir()
vsix = editor / "flow-language-1.0.0.vsix"
shutil.copy2(vsix, stage / "editor")
shutil.copy2(editor / "README.md", stage / "editor")
with ZipFile(vsix) as archive:
    for name in ["server.js", "ThirdPartyNotices.txt", "fsv.tsv"]:
        data = archive.read("extension/dist/" + name)
        (stage / "editor" / name).write_bytes(data)
if not suffix:
    shutil.copy2(root / "sdk/install.sh", stage)
    (stage / "install.sh").chmod(0o755)
    shutil.copy2(root / "sdk/verify.sh", stage)
    (stage / "verify.sh").chmod(0o755)
else:
    shutil.copy2(root / "sdk/path.ps1", stage)
    shutil.copy2(root / "sdk/windows/flow-action.cmd", stage / "bin/flow-action.cmd")

manifest = write_manifest(stage)
signing_key = os.environ.get("FLOW_SIGNING_KEY")
manifest_sig = None
if args.sign or signing_key:
    if not signing_key:
        raise SystemExit("--sign requires FLOW_SIGNING_KEY to be set")
    manifest_sig = sign_file(manifest, Path(signing_key))

files = sorted(
    (p for p in stage.rglob("*") if p.is_file() and p.name not in ("SHA256SUMS", "SHA256SUMS.sig")),
    key=lambda p: p.relative_to(stage.parent).as_posix(),
)
entries = list(files) + [manifest]
if manifest_sig is not None:
    entries.append(manifest_sig)

dt = deterministic_zip_time()
bundle = out / ("Flow-1.0.0-" + target + ".zip")
with ZipFile(bundle, "w", ZIP_DEFLATED) as archive:
    for item in entries:
        rel = item.relative_to(stage).as_posix()
        is_exec = rel.startswith("bin/") or rel in ("install.sh", "verify.sh")
        add_reproducible(archive, item, item.relative_to(stage.parent).as_posix(), is_exec, dt)
with ZipFile(bundle) as archive:
    if archive.testzip():
        raise SystemExit("archive integrity check failed")

bundle_digest = hashlib.sha256(bundle.read_bytes()).hexdigest()
(out / (bundle.name + ".sha256")).write_text(f"{bundle_digest}  {bundle.name}\n", encoding="utf8", newline="\n")
if args.sign or signing_key:
    sign_file(bundle, Path(signing_key))

if args.verify:
    pubkey = Path(os.environ["FLOW_SIGNING_PUBKEY"]) if os.environ.get("FLOW_SIGNING_PUBKEY") else None
    verify_archive(bundle, pubkey=pubkey)
    for name in ("flow", "flowvm", "flowpkg"):
        exe = stage / "bin" / (name + suffix)
        subprocess.run([exe, "--version"], check=True)
        if name == "flowpkg":
            continue
        for src in sorted((stage / "examples").glob("*.flow")):
            if '\nExtern "' in src.read_text(encoding="utf8") or src.read_text(encoding="utf8").startswith('Extern "'):
                continue
            actual = subprocess.run([exe, src], capture_output=True, check=True, timeout=10)
            expected = (root / "tests/fixtures" / (src.stem + ".stdout")).read_bytes()
            if actual.stdout != expected or actual.stderr:
                raise SystemExit(f"{exe} failed {src}")
    with tempfile.TemporaryDirectory() as temp:
        for src in sorted((stage / "examples").glob("*.flow")):
            if '\nExtern "' in src.read_text(encoding="utf8") or src.read_text(encoding="utf8").startswith('Extern "'):
                continue
            artifact = Path(temp) / (src.stem + ".flowb")
            subprocess.run([stage / "bin" / ("flow" + suffix), "build", src, "-o", artifact], check=True)
            actual = subprocess.run([stage / "bin" / ("flowvm" + suffix), artifact], check=True, capture_output=True)
            if actual.stdout != (root / "tests/fixtures" / (src.stem + ".stdout")).read_bytes() or actual.stderr:
                raise SystemExit(f"FlowVM failed {src}")
    print("All SDK source and bytecode example outputs matched")
print(bundle)
