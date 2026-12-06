#!/usr/bin/env python3
"""Public annotation qualification; exact ordered ID comparisons before timings."""
import argparse
import hashlib
import json
from pathlib import Path
import statistics
import subprocess
import tempfile

p = argparse.ArgumentParser(description=__doc__)
for name in ("candidate", "p0", "candidate-cli", "qualified-cli", "fixtures", "report"):
    p.add_argument("--" + name, type=Path, required=True)
p.add_argument("--tier", choices=["smoke", "rich"], required=True)
p.add_argument("--repetitions", type=int, default=3)
a = p.parse_args()
assert a.repetitions >= 3
manifest = json.loads((Path(__file__).parent/"native-manifest.json").read_text())["tiers"][a.tier]
cases = ("metadata", "material", "position", "any", "no_any", "text", "no_text",
         "symbol", "whole_word", "medal", "arrow", "record", "annotation_metadata",
         "annotation_material", "annotation_position", "annotation_or_material",
         "mainline", "variation", "not_variation", "mainline_text")
scoped = {"mainline", "variation", "not_variation", "mainline_text"}
legacy = {
    "metadata": ["--elo", "2200-", "--elo-mode", "both"],
    "material": ["--white-material", "Q0 R1 B0 N0", "--black-material", "Q0 R1 B0 N0"],
    "position": ["--look-for", "Bh7", "--mirror", "hv", "--length", "2"],
    "combined": ["--look-for", "Bh7", "--white-material", "Q0 R1 B0 N0",
                 "--black-material", "Q0 R1 B0 N0"],
}
report = {"tier": a.tier, "archive_sha256": manifest["sha256"], "members": manifest["members"],
          "rows": [], "format_differentials": [], "passed": False,
          "note": "RSS includes mapped input and both complete ID and count operations. Candidate replay diagnostics include topology-only reads; older baselines may exclude them."}
sets = {}
def measured(cmd):
    with tempfile.TemporaryDirectory() as d:
        rss = Path(d)/"rss"
        out = subprocess.run(["/usr/bin/time", "-f", "%M", "-o", str(rss), *cmd],
                             capture_output=True, text=True)
        if out.returncode:
            raise RuntimeError(f"{cmd}: {out.stderr}")
        return out.stdout, int(rss.read_text())
def fingerprint(ids):
    assert all(x < y for x,y in zip(ids,ids[1:]))
    return hashlib.sha256(b"".join(x.to_bytes(8,"little") for x in ids)).hexdigest()
def typed(bin, db, mode, case):
    out,rss = measured([str(bin),str(db),mode,case])
    lines = out.splitlines()
    seconds,count_seconds,count,eligible,replayed,accepted,rejected = lines[0].split("\t")
    ids = tuple(map(int,lines[1:]))
    assert len(ids) == int(count)
    row = dict(seconds=float(seconds),count_seconds=float(count_seconds),count=int(count),
               eligible=int(eligible),replayed=int(replayed),accepted=int(accepted),rejected=int(rejected),
               sha256=fingerprint(ids),rss_kib=rss)
    return ids,row
def cli(bin, db, mode, case):
    cmd = [str(bin),"search",str(db),*legacy[case],"--threads","4","--ids-only","--limit","0","--json"]
    if mode == "positioned": cmd.append("--no-mmap")
    out,rss = measured(cmd)
    row = json.loads(out)
    ids = tuple(row.pop("ids"))
    assert row["complete"] and row["failed"] == 0 and row["matches"] == len(ids)
    row["sha256"] = fingerprint(ids)
    row["rss_kib"] = rss
    return ids,row
def sweep(fmt,db,mode,case,arms,fn,family):
    samples = {arm:[] for arm in arms}
    expected = None
    for n in range(-1,a.repetitions):
        order=list(arms.items())
        if n%2==0: order.reverse()
        for arm,bin in order:
            ids,row=fn(bin,db,mode,case)
            if expected is None: expected=ids
            assert ids==expected,(fmt,mode,case,arm,len(ids),len(expected))
            if n>=0: samples[arm].append(row)
    key=(family,fmt,case)
    if key in sets: assert sets[key]==expected,(family,fmt,case,"I/O parity")
    else: sets[key]=expected
    report["rows"].append(dict(family=family,format=fmt,mode=mode,case=case,samples=samples,
        median_seconds={k:statistics.median(r["seconds"] for r in v) for k,v in samples.items()},
        median_rss_kib={k:statistics.median(r["rss_kib"] for r in v) for k,v in samples.items()}))
    print(family,fmt,mode,case,len(expected),flush=True)
try:
    for fmt in ("cbh","2cbh"):
        db=a.fixtures/(manifest["stem"]+"."+fmt)
        for mode in ("mapped","positioned"):
            for case in cases:
                arms={"candidate":a.candidate}
                arms["p0"]=a.p0
                sweep(fmt,db,mode,case,arms,typed,"typed")
            for case in legacy:
                sweep(fmt,db,mode,case,{"candidate":a.candidate_cli,"qualified":a.qualified_cli},cli,"legacy")
        get=lambda case:set(sets["typed",fmt,case])
        any_ids=get("any")
        no_any=get("no_any")
        assert not any_ids & no_any
        assert len(any_ids|no_any)==manifest["games"]
        assert not get("text") & get("no_text")
        assert not get("variation") & get("not_variation")
        for case in ("record","mainline","variation","mainline_text","text","symbol","whole_word","medal","arrow"):
            assert get(case)<=any_ids, (fmt,case)
        assert get("mainline_text")<=get("mainline")
        for case in ("metadata","material","position"):
            assert get("annotation_"+case)==any_ids & get(case)
        assert get("annotation_or_material")==any_ids | get("material")
    for case in cases:
        cbh=set(sets["typed","cbh",case]); native=set(sets["typed","2cbh",case])
        # Native annotation inventories can differ despite equal PGN projection.
        # Retain both directional membership differences; do not infer that
        # original native structured annotations are equivalent.
        delta={"case":case,"classic_only":len(cbh-native),"modern_only":len(native-cbh),
               "classic_only_sha256":fingerprint(sorted(cbh-native)),
               "modern_only_sha256":fingerprint(sorted(native-cbh))}
        report["format_differentials"].append(delta)
        if case in ("metadata","material","position"):
            assert cbh==native,delta
    report["passed"]=True
finally:
    a.report.parent.mkdir(parents=True,exist_ok=True)
    a.report.write_text(json.dumps(report,indent=2)+"\n")
