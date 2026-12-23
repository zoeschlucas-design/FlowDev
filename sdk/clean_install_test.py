"""Simulate a clean-machine Flow SDK install, stripped-PATH execution, and uninstall."""
from pathlib import Path
import argparse
import os
import subprocess
import sys
import tempfile
from zipfile import ZipFile
from sign import verify_manifest


def run_clean_install_test(bundle: Path, root: Path) -> None:
    if not bundle.is_file():
        raise RuntimeError(f"SDK bundle not found: {bundle}")

    with tempfile.TemporaryDirectory(prefix="flow-clean-machine-") as temp:
        base = Path(temp)
        extract_dir = base / "extract"
        extract_dir.mkdir()
        with ZipFile(bundle) as archive:
            archive.extractall(extract_dir)
            for info in archive.infolist():
                if info.external_attr >> 16 & 0o111:
                    (extract_dir / info.filename).chmod(0o755)

        sdk_src = extract_dir / "Flow"
        verify_manifest(sdk_src)

        clean_home = base / "home"
        clean_home.mkdir()
        prefix = base / "custom-prefix"

        # Stripped clean-machine environment: no rust/cargo/repo paths on PATH.
        stripped_env = {
            "HOME": str(clean_home),
            "SHELL": "/bin/sh",
            "PATH": "/bin:/usr/bin",
            "PREFIX": str(prefix),
        }

        subprocess.run(["sh", str(sdk_src / "install.sh")], env=stripped_env, check=True, timeout=20)
        if not (prefix / "bin/flow").is_file():
            raise RuntimeError("install.sh did not populate PREFIX/bin/flow")
        profile = clean_home / ".profile"
        if not profile.is_file() or str(prefix / "bin") not in profile.read_text(encoding="utf8"):
            raise RuntimeError("install.sh did not record PREFIX/bin in .profile")

        # Run tools exclusively from PREFIX/bin under stripped PATH.
        tool_env = {
            "HOME": str(clean_home),
            "PATH": f"{prefix / 'bin'}:/bin:/usr/bin",
        }
        work = base / "work"
        work.mkdir()

        for tool in ("flow", "flowvm", "flowpkg"):
            out = subprocess.run([tool, "--version"], env=tool_env, cwd=work, check=True, capture_output=True, text=True, timeout=10)
            if "1.0.0" not in out.stdout:
                raise RuntimeError(f"Unexpected version output from {tool}: {out.stdout!r}")

        fixtures = root / "tests/fixtures"
        for src in sorted((prefix / "examples").glob("*.flow")):
            if '\nExtern "' in src.read_text(encoding="utf8") or src.read_text(encoding="utf8").startswith('Extern "'):
                continue
            expected = (fixtures / (src.stem + ".stdout")).read_bytes()
            direct = subprocess.run(["flow", str(src)], env=tool_env, cwd=work, check=True, capture_output=True, timeout=10)
            if direct.stdout != expected or direct.stderr:
                raise RuntimeError(f"Clean-install flow output mismatch for {src.name}")
            artifact = work / (src.stem + ".flowb")
            subprocess.run(["flow", "build", str(src), "-o", str(artifact)], env=tool_env, cwd=work, check=True, capture_output=True, timeout=10)
            vm = subprocess.run(["flowvm", str(artifact)], env=tool_env, cwd=work, check=True, capture_output=True, timeout=10)
            if vm.stdout != expected or vm.stderr:
                raise RuntimeError(f"Clean-install flowvm output mismatch for {src.name}")

        # Verify clean uninstall removes PREFIX and strips the PATH entry.
        subprocess.run(["sh", str(sdk_src / "install.sh"), "--uninstall"], env=stripped_env, check=True, timeout=20)
        if prefix.exists():
            raise RuntimeError(f"Uninstall left behind {prefix}")
        if str(prefix / "bin") in profile.read_text(encoding="utf8"):
            raise RuntimeError("Uninstall left behind PATH entry in .profile")

    print("Clean-machine SDK install, stripped-PATH verification, and uninstall passed")


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    parser = argparse.ArgumentParser(description="Run Flow SDK clean-machine install test")
    parser.add_argument("--bundle", type=Path, default=None)
    args = parser.parse_args()
    bundle = args.bundle
    if bundle is None:
        host = subprocess.check_output(["rustc", "-vV"], text=True).split("host: ")[1].splitlines()[0]
        bundle = root / "target/sdk" / f"Flow-1.0.0-{host}.zip"
    run_clean_install_test(bundle, root)
    return 0


if __name__ == "__main__":
    sys.exit(main())
