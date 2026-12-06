#!/usr/bin/env python3
"""Paired RSS, elapsed time and ordered ID parity for the qualified candidate.

P0 has no Material CLI, so that arm is compared only on equivalent released
Position/header/ending queries. RSS includes resident file-backed mappings.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import runpy
import statistics
import subprocess
import tempfile

root = Path(__file__).parent
P = runpy.run_path(str(root / "position-bench.py"))["CASES"]
M = runpy.run_path(str(root / "material-bench.py"))["MATERIAL"]
parser = argparse.ArgumentParser(description=__doc__)
for arg in ("candidate", "active", "accepted", "p0", "baseline", "fixtures", "report"):
    parser.add_argument("--" + arg, type=Path, required=True)
parser.add_argument("--tier", choices=["smoke","rich","standard"], required=True)
parser.add_argument("--repetitions", type=int, default=3)
a = parser.parse_args()
assert a.repetitions > 0
manifest = json.loads((root/"native-manifest.json").read_text())["tiers"][a.tier]
cases = {**{"position_"+k:v for k,v in P.items()},
         **{"material_"+k:v for k,v in M.items()},
         "metadata":["--elo","2200-","--elo-mode","both"],
         "ending":["--result","mate"]}
if a.tier == "standard":
    cases = {k:cases[k] for k in ("position_rare","position_window","position_mirrors_length",
             "metadata","ending","material_rook","material_backward","material_passed","material_combined")}
report = {"tier":a.tier,"archive_sha256":manifest["sha256"],"members":manifest["members"],
          "rss_unit":"KiB","passed":False,"rows":[]}

def run(bin, db, args, mode, threads, count):
    with tempfile.TemporaryDirectory() as tmp:
        rss = Path(tmp)/"rss"
        cmd = ["/usr/bin/time","-f","%M","-o",str(rss),str(bin.resolve()),
               "search",str(db),*args,"--threads",str(threads),"--ids-only","--limit","0","--json"]
        if mode == "positioned":
            cmd.append("--no-mmap")
        env = {k:v for k,v in os.environ.items() if k not in ("CBVAULT_NO_MMAP","CBVAULT_MMAP")}
        output = subprocess.run(cmd,check=True,capture_output=True,text=True,env=env)
        row = json.loads(output.stdout)
        ids = row.pop("ids")
        assert row["complete"] and row["failed"] == 0 and row["records"] == count
        assert row["matches"] == len(ids) and all(0 < i <= count for i in ids)
        assert all(x < y for x,y in zip(ids,ids[1:]))
        row["ids_sha256"] = hashlib.sha256(b"".join(i.to_bytes(4,"little") for i in ids)).hexdigest()
        row["peak_rss_kib"] = int(rss.read_text().strip())
        return row

def sig(row):
    return tuple(row[k] for k in ("matches","ids_sha256","records","replayed","failed"))

try:
    for ext in ("cbh","2cbh"):
        db = a.fixtures/(manifest["stem"]+"."+ext)
        count = manifest["slots"][ext] - (ext == "2cbh")
        for case,args in cases.items():
            arms = {"candidate":a.candidate,"active":a.active,"accepted":a.accepted}
            if not case.startswith("material_"):
                arms.update(p0=a.p0,baseline=a.baseline)
            for mode in ("mapped","positioned"):
                for threads in ((4,) if a.tier == "standard" else (1,4)):
                    samples = {k:[] for k in arms}
                    for rep in range(-1,a.repetitions):
                        order = list(arms)
                        if rep % 2 == 0: order.reverse()
                        for arm in order:
                            row = run(arms[arm],db,args,mode,threads,count)
                            if samples[arm]: assert sig(row) == sig(samples[arm][0]), (case,arm)
                            if rep >= 0: samples[arm].append(row)
                    expected = sig(samples["candidate"][0])
                    for arm,rows in samples.items():
                        actual = sig(rows[0])
                        assert actual[:2] == expected[:2], (ext,case,arm,actual,expected)
                        if arm in ("accepted","active"):
                            assert actual == expected, (ext,case,arm,actual,expected)
                    record = dict(format=ext,case=case,mode=mode,threads=threads,samples=samples,
                                  median_seconds={k:statistics.median(r["seconds"] for r in v) for k,v in samples.items()},
                                  median_peak_rss_kib={k:statistics.median(r["peak_rss_kib"] for r in v) for k,v in samples.items()})
                    report["rows"].append(record)
                    print(json.dumps(record),flush=True)
    report["passed"]=True
finally:
    a.report.parent.mkdir(parents=True,exist_ok=True)
    a.report.write_text(json.dumps(report,indent=2)+"\n")
