"""Verify an extracted SDK using only its own binaries and user files."""
from pathlib import Path
import hashlib
import os
import subprocess
import tempfile
from zipfile import ZipFile
from sign import verify_manifest, verify_signature


def verify_archive(bundle, pubkey=None):
    with tempfile.TemporaryDirectory(prefix="Flow clean home ") as temp:
        home = Path(temp)
        sdk = home / "Flow"
        with ZipFile(bundle) as archive:
            archive.extractall(home)
            for info in archive.infolist():
                if info.external_attr >> 16 & 0o111:
                    (home / info.filename).chmod(0o755)
        verify_manifest(sdk)
        bundle_path = Path(bundle)
        bundle_sha = bundle_path.parent / (bundle_path.name + ".sha256")
        if bundle_sha.is_file():
            expected_digest, _ = bundle_sha.read_text(encoding="utf8").strip().split("  ", 1)
            if hashlib.sha256(bundle_path.read_bytes()).hexdigest() != expected_digest:
                raise RuntimeError(f"Bundle checksum mismatch for {bundle_path.name}")
        if pubkey is not None:
            verify_signature(sdk / "SHA256SUMS", Path(pubkey))
            bundle_sig = Path(str(bundle_path) + ".sig")
            if bundle_sig.is_file():
                verify_signature(bundle_path, Path(pubkey), bundle_sig)

        env = dict(os.environ, HOME=str(home))
        if os.name != "nt":
            env.update(SHELL="/bin/sh", PATH="/bin:/usr/bin")
            for _ in range(2):
                subprocess.run(["sh", sdk / "install.sh"], env=env, check=True, timeout=20)
            if (home / ".profile").read_text().count("flow-sdk/bin") != 1:
                raise RuntimeError("Duplicate or absent PATH entry")
            sdk = home / ".local/share/flow-sdk"
            subprocess.run(["sh", "-c", '. "$HOME/.profile" && flow --version'],
                           env=env, check=True, timeout=10)

        env["PATH"] = str(sdk / "bin")
        work = home / "project with spaces"
        work.mkdir()

        def run(tool, *args, stdin=None):
            executable = sdk / "bin" / (tool + (".exe" if os.name == "nt" else ""))
            return subprocess.run([executable, *args], cwd=work, env=env, check=True,
                                  capture_output=True, input=stdin, timeout=15).stdout

        lib = sdk / "stdlib"
        run("flow", "tasks", lib / "tasks/report.flowtasks", "--jobs", "2",
            "--read", f"readings={lib / 'tasks/readings.txt'}", "--create", "report=final.txt")
        if (work / "final.txt").read_bytes() != b"Opening balance\nAmount received\nClosing balance: 55.25\n":
            raise RuntimeError("FlowIO report failed")
        for grants in ([], ["--read", f"readings={lib / 'tasks/readings.txt'}"],
                       ["--read", f"readings={lib / 'tasks/readings.txt'}", "--create", "report=final.txt"]):
            try:
                run("flowvm", "tasks", lib / "tasks/report.flowtasks", "--jobs", "2", *grants)
            except subprocess.CalledProcessError as error:
                if error.stdout or not error.stderr:
                    raise RuntimeError("Expected an isolated FlowIO diagnostic") from error
            else:
                raise RuntimeError("FlowIO permitted missing grants or overwrite")
        for tool in ("flow", "flowvm"):
            result = run(tool, "tasks", lib / "tasks/invoice.flowtasks", "--jobs", "2")
            if result != b"Parts\nLabor\nInvoice total: 127.5\n":
                raise RuntimeError("Task scheduler failed")
        run("flow", "--collections", "specialize", lib / "FlowSequence.flowtemplate",
            "element=text", "-o", "sequence.flow")
        run("flow", "--collections", "compose", lib / "demos/reverse.flow",
            "sequence.flow", "-o", "reverse.flow")
        run("flow", "--collections", "build", "reverse.flow")
        if run("flowvm", "reverse.flowb") != b"Jo\nLucas\nAda\n":
            raise RuntimeError("Sequence specialization failed")
        run("flow", "build", lib / "demos/squares.flow", "-o", "squares.flowb")
        if run("flowvm", "parallel", "squares.flowb", "--jobs", "2",
               stdin=b"2\n-3\n") != b"Input\n2 squared = 4\nInput\n-3 squared = 9\n":
            raise RuntimeError("Parallel record processing failed")
        for demo, sources, flags, expected in [
            ("gauge", ["FlowCore"], [], b"false\n100\n"),
            ("statistics", ["FlowCore", "FlowMath"], ["--collections"], b"18\n4.5\n11\n"),
            ("trajectory", ["FlowPhysics"], [], b"3 s: 5.855 m, -29.43 m/s, 866.1249 J\n"),
        ]:
            source = demo + ".flow"
            run("flow", *flags, "compose", lib / "demos" / source,
                *(lib / (name + ".flow") for name in sources), "-o", source)
            run("flow", *flags, "build", source)
            actual = run("flowvm", demo + ".flowb")
            if actual != run("flow", *flags, source) or not actual.endswith(expected):
                raise RuntimeError("Library mismatch in " + demo)

        run("flow", "build", sdk / "tools/select-version.flow", "-o", "select.flowb")
        selection = run("flowvm", "select.flowb", stdin=b"true\n1\n0\n0\n2\n2\n0\n0\n1\n0\n0\n")
        if selection.splitlines()[-1] != b"Selected 1.0.0":
            raise RuntimeError("Flow version selection failed")
        (work / "Flow.pkg").write_bytes(b"greet ^1.0.0\n")
        package = work / "packages/greet/1.0.0"
        package.mkdir(parents=True)
        (package / "Flow.pkg").write_bytes(b"")
        (package / "main.flow").write_bytes(b'Say "Offline SDK"\n')
        run("flowpkg", "lock")
        (work / "packages").rename(work / "disconnected")
        run("flowpkg", "install", "--from-lock")
        run("flowpkg", "verify")
        run("flow", "build", "flow-vendor/greet/main.flow", "-o", "greet.flowb")
        if run("flowvm", "greet.flowb") != b"Offline SDK\n":
            raise RuntimeError("Offline execution failed")
        print("Extracted SDK checksums, package replay and isolated execution passed")
