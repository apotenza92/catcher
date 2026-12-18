"""Pin Handy's best English dictation model for the next Input Router build."""
import json
import tomllib
import re
import sys
import urllib.request
from pathlib import Path

url = "https://raw.githubusercontent.com/cjpais/Handy/main/src-tauri/src/catalog/catalog.json"
root = Path(__file__).resolve().parents[1]
with urllib.request.urlopen(url, timeout=20) as response:
    catalog = json.load(response)
model = next(m for m in catalog["models"] if m["id"] == catalog["englishPicks"]["best"])
file = model["files"][model["quant"]]
engine = next(p["version"] for p in tomllib.loads((root / "Cargo.lock").read_text())["package"] if p["name"] == "transcribe-cpp")
def version(v):
    return tuple(map(int, v.split(".")))

if not (catalog["schema"] == 2 and "en" in model["languages"]
        and version(model["minEngine"]) <= version(engine)
        and re.fullmatch(r"handy-computer/[A-Za-z0-9_.-]+", model["repository"])
        and re.fullmatch("[a-f0-9]{40}",model["revision"])
        and re.fullmatch(r"[A-Za-z0-9_.-]+\.gguf",file["filename"])
        and re.fullmatch("[a-f0-9]{64}",file["sha256"])
        and 0 < file["size"] <= 2_000_000_000):
    sys.exit("Handy recommendation requires a compatibility review")
pin = root / "model.json"
new = {k:model[k] for k in ("name","repository","revision")}
new.update({k:file[k] for k in ("filename","size","sha256")})
if "--check" in sys.argv:
    if new != json.loads(pin.read_text()):
        sys.exit("Handy's English pick changed. Run scripts/sync-model.py and test transcription.")
else:
    if pin.exists() and json.loads(pin.read_text()) != new:
        (root / "fallback.json").write_text(pin.read_text())
    pin.write_text(json.dumps(new, indent=2)+"\n")
print(new["name"],file["filename"])
