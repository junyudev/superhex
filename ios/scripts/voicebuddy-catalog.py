"""Keep upstream lookup keys intact. Brand only display strings at project generation."""
import json
import re
from pathlib import Path

ios = Path(__file__).resolve().parent.parent
catalog = json.loads((ios / "HEXMobile/Localizable.xcstrings").read_text())
dest = ios / ".voicebuddy"
dest.mkdir(exist_ok=True)

def branded(value):
    if value == "iOS 18 translates only with Hex open":
        return "iOS 18: Open VoiceBuddy to translate"
    return re.sub(r"\bHex\b", "VoiceBuddy", value)

for key, entry in catalog["strings"].items():
    texts = entry.get("localizations", {})
    if branded(key) != key and "en" not in texts:
        entry.setdefault("localizations", {})["en"] = {
            "stringUnit": {"state": "translated", "value": branded(key)}
        }
    for translation in texts.values():
        if unit := translation.get("stringUnit"):
            unit["value"] = branded(unit["value"])

(dest / "Localizable.xcstrings").write_text(json.dumps(catalog, ensure_ascii=False, indent=2))
