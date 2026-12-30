#!/usr/bin/env python3
"""Report exact V3 ledger coverage by original module; never a release verdict."""
import argparse
import collections
import json
from pathlib import Path
from v3_release_gate import ROOT, load_ledger, LEVELS

LEVEL_ORDER = ("verified", "partial", "fixture-only", "unimplemented")

def summarize(root):
    items = load_ledger(root)
    modules = {}
    for identifier, x in items.items():
        if x["kind"] == "page":
            n = int(x["reference"]["模块编号"])
            m = modules.setdefault(n, {"name":x["reference"]["模块"], "pages":collections.Counter(), "cases":collections.Counter()})
            m["pages"][x["level"]] += 1
    for identifier, x in items.items():
        if x["kind"] == "test":
            n = int(items[x["reference"]["界面编号"]]["reference"]["模块编号"])
            modules[n]["cases"][x["level"]] += 1
    def counts(counter):
        return {level:counter[level] for level in LEVEL_ORDER}
    totals={k:counts(collections.Counter(x["level"] for x in items.values() if x["kind"] == k)) for k in ("page","test","flow")}
    return {"release_approved":False,"warning":"Evidence accounting only; exact release gate and independent native review required.",
            "totals":totals,"modules":[{"number":n,"name":modules[n]["name"],"pages":counts(modules[n]["pages"]),"cases":counts(modules[n]["cases"])} for n in sorted(modules)]}

def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--json",action="store_true")
    p.add_argument("--root",type=Path,default=ROOT)
    a=p.parse_args()
    data=summarize(a.root)
    if a.json: print(json.dumps(data,ensure_ascii=False,indent=2));return
    print("V3 implementation/evidence coverage (NOT release approval)")
    print("Module                       Page: verified / partial / fixture / missing     Case: verified / partial / fixture / missing")
    def s(x):return " / ".join(str(x[k]) for k in LEVEL_ORDER)
    for m in data["modules"]:
        print(f'{m["number"]:02d} {m["name"]:18} {s(m["pages"]):>24} {s(m["cases"]):>34}')
    for k in ("page","test","flow"):print(k,s(data["totals"][k]))
if __name__=="__main__":main()
