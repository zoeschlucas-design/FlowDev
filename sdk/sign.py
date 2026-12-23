"""Deterministic SHA256SUMS manifest and detached signature pipeline for Flow SDK."""
from pathlib import Path
import argparse
import hashlib
import os
import subprocess
import sys


def write_manifest(stage: Path) -> Path:
    files = sorted(
        p for p in stage.rglob("*")
        if p.is_file() and p.name not in ("SHA256SUMS", "SHA256SUMS.sig")
    )
    manifest = stage / "SHA256SUMS"
    lines = [
        f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(stage).as_posix()}\n"
        for p in files
    ]
    manifest.write_text("".join(lines), encoding="utf8", newline="\n")
    return manifest


def verify_manifest(stage: Path) -> int:
    manifest = stage / "SHA256SUMS"
    if not manifest.is_file():
        raise RuntimeError(f"Missing SHA256SUMS manifest in {stage}")
    expected = {}
    for line in manifest.read_text(encoding="utf8").splitlines():
        if not line.strip():
            continue
        digest, name = line.split("  ", 1)
        target = stage / name
        if not target.is_file():
            raise RuntimeError(f"Missing manifest file: {name}")
        actual = hashlib.sha256(target.read_bytes()).hexdigest()
        if actual != digest:
            raise RuntimeError(f"SDK checksum mismatch for {name}")
        expected[name] = digest
    actual_files = {
        p.relative_to(stage).as_posix()
        for p in stage.rglob("*")
        if p.is_file() and p.name not in ("SHA256SUMS", "SHA256SUMS.sig")
    }
    extra = sorted(actual_files - set(expected))
    if extra:
        raise RuntimeError(f"Unexpected unmanifested files in SDK: {', '.join(extra)}")
    return len(expected)


def sign_file(target: Path, key_path: Path, sig_path: Path | None = None) -> Path:
    out = sig_path or Path(str(target) + ".sig")
    subprocess.run(
        ["openssl", "dgst", "-sha256", "-sign", str(key_path), "-out", str(out), str(target)],
        check=True,
        capture_output=True,
    )
    return out


def verify_signature(target: Path, pubkey_path: Path, sig_path: Path | None = None) -> None:
    sig = sig_path or Path(str(target) + ".sig")
    if not sig.is_file():
        raise RuntimeError(f"Missing detached signature: {sig}")
    result = subprocess.run(
        ["openssl", "dgst", "-sha256", "-verify", str(pubkey_path), "-signature", str(sig), str(target)],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise RuntimeError(f"Signature verification failed for {target.name}: {result.stderr.strip() or result.stdout.strip()}")


def main() -> int:
    parser = argparse.ArgumentParser(description="Flow SDK manifest & signing tool")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_man = sub.add_parser("manifest")
    p_man.add_argument("dir", type=Path)

    p_vman = sub.add_parser("verify-manifest")
    p_vman.add_argument("dir", type=Path)

    p_sign = sub.add_parser("sign")
    p_sign.add_argument("file", type=Path)
    p_sign.add_argument("--key", type=Path, default=None)
    p_sign.add_argument("--out", type=Path, default=None)

    p_ver = sub.add_parser("verify")
    p_ver.add_argument("file", type=Path)
    p_ver.add_argument("--pubkey", type=Path, default=None)
    p_ver.add_argument("--sig", type=Path, default=None)

    args = parser.parse_args()
    if args.cmd == "manifest":
        path = write_manifest(args.dir)
        print(path)
    elif args.cmd == "verify-manifest":
        count = verify_manifest(args.dir)
        print(f"Verified {count} files in {args.dir / 'SHA256SUMS'}")
    elif args.cmd == "sign":
        key = args.key or (Path(os.environ["FLOW_SIGNING_KEY"]) if os.environ.get("FLOW_SIGNING_KEY") else None)
        if not key:
            raise SystemExit("Provide --key or set FLOW_SIGNING_KEY")
        sig = sign_file(args.file, key, args.out)
        print(sig)
    elif args.cmd == "verify":
        pub = args.pubkey or (Path(os.environ["FLOW_SIGNING_PUBKEY"]) if os.environ.get("FLOW_SIGNING_PUBKEY") else None)
        if not pub:
            raise SystemExit("Provide --pubkey or set FLOW_SIGNING_PUBKEY")
        verify_signature(args.file, pub, args.sig)
        print(f"Verified signature for {args.file}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
