#!/usr/bin/env python3
"""Sign or verify the exact Windows and Linux packages in a release directory."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile

root = Path(__file__).resolve().parents[1]
args = argparse.ArgumentParser()
args.add_argument("dist", type=Path)
args.add_argument("--verify", action="store_true")
options = args.parse_args()
version = tomllib.loads((root / "Cargo.toml").read_text())["package"]["version"]
feed = options.dist / "Catcher-updates.txt"
data = {"schema": "catcher-stable-v1", "version": version}
for platform, ext in (("windows-x64", "zip"), ("linux-x64", "tar.gz")):
    path = options.dist / f"Catcher-v{version}-{platform}.{ext}"
    if ext == "zip":
        with zipfile.ZipFile(path) as package:
            binary = package.read("Catcher/catcher.exe")
    else:
        with tarfile.open(path) as package:
            binary = package.extractfile("Catcher/catcher").read()
    data[platform] = {
        "archive": hashlib.sha256(path.read_bytes()).hexdigest(),
        "executable": hashlib.sha256(binary).hexdigest(),
    }

body = json.dumps(data, sort_keys=True, separators=(",", ":")).encode() + b"\n"
public = (root / "release/sparkle.pub").read_text().strip()
with tempfile.TemporaryDirectory() as tmp:
    payload = Path(tmp) / "payload.bin"
    payload.write_bytes(body)
    if options.verify:
        signature, signed = feed.read_bytes().split(b"\n", 1)
        if signed != body:
            raise SystemExit("Feed does not match the tagged packages")
    else:
        tools = Path(subprocess.check_output([root / "scripts/sparkle.sh"], text=True).strip()) / "bin"
        account = ["--account", "com.apotenza.InputRouter"]
        if subprocess.check_output([tools / "generate_keys", *account, "-p"], text=True).strip() != public:
            raise SystemExit("Wrong signing key")
        signature = subprocess.check_output([tools / "sign_update", *account, "-p", payload]).strip()
    key = Path(tmp) / "key.der"
    key.write_bytes(bytes.fromhex("302a300506032b6570032100") + base64.b64decode(public, validate=True))
    sig = Path(tmp) / "signature"
    sig.write_bytes(base64.b64decode(signature, validate=True))
    subprocess.run(["openssl", "pkeyutl", "-verify", "-pubin", "-inkey", key, "-keyform", "DER",
                    "-rawin", "-in", payload, "-sigfile", sig], check=True)
    if not options.verify:
        feed.write_bytes(signature + b"\n" + body)
