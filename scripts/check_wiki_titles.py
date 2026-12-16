#!/usr/bin/env python3
"""Validate Wikipedia titles in assets/kb/seed.txt using the batched Action API (20 titles/request)."""
import json, sys, time, urllib.parse, urllib.request
titles = []
for line in open(sys.argv[1], encoding="utf-8"):
    if line.startswith("#") or not line.strip():
        continue
    t = [p.strip() for p in line.split("|")][5]
    if t != "-" and t not in titles:
        titles.append(t)
bad = []
for i in range(0, len(titles), 20):
    batch = titles[i:i + 20]
    q = urllib.parse.urlencode({"action": "query", "format": "json", "formatversion": "2", "prop": "extracts|revisions|pageprops|info",
                                "inprop": "url", "exintro": "1", "explaintext": "1", "exlimit": "20", "rvprop": "ids", "ppprop": "disambiguation",
                                "redirects": "1", "titles": "|".join(batch)})
    req = urllib.request.Request("https://en.wikipedia.org/w/api.php?" + q, headers={"User-Agent": "QuickT-seed-check/1.0 (local dev)"})
    data = json.load(urllib.request.urlopen(req, timeout=20))["query"]
    alias = {}
    for k in ("normalized", "redirects"):
        for m in data.get(k, []):
            alias[m["from"]] = m["to"]
    pages = {p["title"]: p for p in data["pages"]}
    for t in batch:
        r = t
        while r in alias:
            r = alias[r]
        p = pages.get(r)
        if not p or p.get("missing"):
            bad.append((t, "missing"))
        elif "disambiguation" in p.get("pageprops", {}):
            bad.append((t, "disambiguation"))
        elif len(p.get("extract", "")) < 40:
            bad.append((t, "short extract"))
        else:
            print("ok", t, "->", r)
    time.sleep(1.0)
print("BAD:", len(bad))
for b in bad:
    print("  ", b)
