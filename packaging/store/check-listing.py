"""Check the lengths of the texts in listing.md against the Store limits."""

import re
from pathlib import Path

text = Path(__file__).with_name("listing.md").read_text(encoding="utf-8")
bad = False
for lang, kind, limit, body in re.findall(r"```text (en|ar) (\w+) (\d+)\n(.*?)\n```", text, re.S):
    lines = body.split("\n") if kind in ("features", "terms") else [body]
    longest = max(map(len, lines))
    ok = longest <= int(limit)
    if kind == "features":
        ok &= len(lines) <= 20
    if kind == "terms":
        ok &= len(lines) <= 7 and len({w for t in lines for w in t.split()}) <= 21
    bad |= not ok
    print(f"{'ok ' if ok else 'BAD'} {lang} {kind}: {len(lines)} item(s), longest {longest} of {limit}")
raise SystemExit(bad)
