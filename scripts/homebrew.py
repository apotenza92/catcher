"""Prepare the stable publication bundle consumed by apotenza92/homebrew-tap."""
import hashlib
import json
import os
from pathlib import Path
import re
import tarfile
import tomllib

tag = os.environ["GITHUB_REF_NAME"]
version = tomllib.loads(Path("Cargo.toml").read_text())["package"]["version"]
if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag) or tag != f"v{version}":
    raise SystemExit("Release tag and Cargo version must match")
repo = "apotenza92/catcher"
root = Path("publication")
(root / "Casks").mkdir(parents=True, exist_ok=True)
cask = root / "Casks/catcher.rb"
artifacts = []
blocks = []
for arch, platform in [("arm64", "arm"), ("x64", "intel")]:
    name = f"Catcher-{tag}-macos-{arch}.zip"
    path = Path("dist") / name
    sha = hashlib.sha256(path.read_bytes()).hexdigest()
    url = f"https://github.com/{repo}/releases/download/{tag}/{name}"
    artifacts.append(dict(name=name, url=url, size=path.stat().st_size, sha256=sha,
                          channel="stable", architecture=arch))
    template = url.replace(tag, "v#{version}")
    blocks.append(f'''  on_{platform} do
    sha256 "{sha}"

    url "{template}"
  end''')
cask.write_text(f'''cask "catcher" do
  version "{version}"

{chr(10).join(blocks)}

  name "Catcher"
  desc "Local dictation, quick prompts and keyboard navigation"
  homepage "https://github.com/apotenza92/catcher"

  depends_on macos: :sonoma

  app "Catcher.app"

  zap trash: "~/Library/Caches/com.apotenza.InputRouter"
end
''')
manifest = root / "manifest.json"
manifest.write_text(json.dumps(dict(
    schema_version=1, product="catcher", source_repository=repo, release_tag=tag,
    release_commit=os.environ["GITHUB_SHA"], channel="stable", casks=[cask.name],
    artifacts=artifacts, applications={"stable": "Catcher.app"},
    bundle_identifiers={"stable": "com.apotenza.InputRouter"},
    architectures=["arm64", "x64"], minimum_macos="14.4",
    native_validation=dict(workflow_run_id=int(os.environ["GITHUB_RUN_ID"]),
                           workflow_run_attempt=int(os.environ["GITHUB_RUN_ATTEMPT"]),
                           jobs=["verify-macos"]),
), indent=2) + "\n")
checksums = root / "SHA256SUMS"
checksums.write_text("".join(
    f"{hashlib.sha256(p.read_bytes()).hexdigest()}  {p.relative_to(root)}\n"
    for p in [manifest, cask]))
with tarfile.open("homebrew-publication.tar.gz", "w:gz") as output:
    for path in [checksums, manifest, cask]:
        output.add(path, arcname=str(path.relative_to(root)))
