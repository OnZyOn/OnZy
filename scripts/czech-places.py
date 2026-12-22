"""Rebuild the offline spelling list from a local copy of Unicode CLDR 47.0.0.
https://raw.githubusercontent.com/unicode-org/cldr-json/47.0.0/cldr-json/cldr-dates-full/main/cs/timeZoneNames.json
See LICENCE-TRETICH-STRAN.md for the Unicode license.
"""
import json
import sys
import unicodedata
from pathlib import Path


def cities(node):
    if isinstance(node, dict):
        for key, value in node.items():
            if key == "exemplarCity":
                yield value
            else:
                yield from cities(value)


data = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
zones = data["main"]["cs"]["dates"]["timeZoneNames"]["zone"]
variants = {}
for city in cities(zones):
    if not city[0].isupper():
        continue
    base = "".join(c for c in unicodedata.normalize("NFD", city.lower())
                   if unicodedata.category(c) != "Mn")
    variants.setdefault(base, set()).add(city)
names = sorted(name for key, group in variants.items() if len(group) == 1
               for name in group if key != name.lower())
output = Path(__file__).resolve().parents[1] / "src" / "cs-places.txt"
output.write_text("".join(name + "\n" for name in names), encoding="utf-8")
