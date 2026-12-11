"""Check recorded public evidence. Python 3.8+, no dependencies."""
from pathlib import Path
import hashlib
import json

ROOT = Path(__file__).resolve().parents[1]


def read(relative):
    return json.loads((ROOT / relative).read_text(encoding="utf-8-sig"))


template = (ROOT / "assets/template.luac").read_bytes()
spec = read("assets/build_spec.json")
patch = read("docs/evidence/template_patch.json")
marker = bytes.fromhex("04866b6f2d4b5204836a61")
digest = hashlib.sha256(template).hexdigest()
assert digest == spec["template_sha256"] == patch["patched_sha256"]
assert len(template) == 22098
assert template.count(marker) == 1 and template.index(marker) == 12361
assert patch["text"] == "ko-KR" and patch["voice"] == "ja"
assert len(patch["binary_changes"]) == 15
for change in patch["binary_changes"]:
    start, end = change["patched_file_offset"], change["patched_end"]
    assert template[start:end].hex() == change["replacement_hex"]
    assert change["original_end"] - change["original_file_offset"] == len(
        bytes.fromhex(change["original_hex"])
    )
    assert end - start == len(bytes.fromhex(change["replacement_hex"]))
independent = read("docs/evidence/independent_validation.json")
assert independent["profiles_independently_unpacked"] == 56
assert independent["lua_bytecode_cases_passed"] == 112
assert len(independent["profiles"]) == 56
runtime = read("docs/evidence/runtime_audio.json")
assert runtime["native_audio_culture_runtime_verified"]
assert not runtime["audible_dialogue_verified"]
print("PASS: template, 15 patch ranges, 56 profile records, runtime scope")
print("Recorded evidence only; this does not execute the target game.")
