#!/usr/bin/env python3
"""Separate allocation counts from paired timed random-game retrieval."""
import json, os, pathlib, runpy, statistics, sys
tier, root, base, head, report = sys.argv[1:]
here = pathlib.Path(__file__).parent
checked = runpy.run_path(str(here / "native-bench.py"))["checked_json"]
m = json.loads((here / "native-manifest.json").read_text())["tiers"][tier]
rows = []
for fmt in ("cbh","2cbh"):
    db = pathlib.Path(root) / (m["stem"] + "." + fmt)
    for mapped in (True, False):
        os.environ.pop("CBVAULT_MMAP", None)
        os.environ.pop("CBVAULT_NO_MMAP", None)
        if not mapped:
            os.environ["CBVAULT_NO_MMAP"]="1"
        for op in ("random-moves","random-pgn","random-pgn-noann"):
            samples = {"base": [], "head": []}
            alloc = {}
            signature = None
            for rep in range(-1,5):
                order = [("base",base),("head",head)]
                if rep%2:
                    order.reverse()
                for rev,exe in order:
                    v,_=checked([exe,db,m["games"],op,1])
                    sig=[v[k] for k in ("count","units","fingerprint")]
                    assert v["count"]==2048
                    if signature is None:
                        signature=sig
                    assert sig==signature,(fmt,mapped,op,rev,sig,signature)
                    if rep>=0:
                        samples[rev].append(v)
            for rev,exe in (("base",base),("head",head)):
                v,_=checked([exe,db,m["games"],op,1,"--alloc"])
                assert [v[k] for k in ("count","units","fingerprint")]==signature
                alloc[rev]=v["allocation_calls"]
            summary={r:{k:statistics.median(v[k] for v in ss) for k in
                        ("seconds","p50_ns","p95_ns","p99_ns","peak_rss_kib")} for r,ss in samples.items()}
            row=dict(format=fmt,mapped=mapped,workload=op,summary=summary,allocations=alloc,
                     speedup=summary["base"]["seconds"]/summary["head"]["seconds"],signature=signature,samples=samples)
            rows.append(row)
            pathlib.Path(report).write_text(json.dumps(dict(tier=tier,rows=rows),indent=2))
            print(json.dumps({k:v for k,v in row.items() if k!="samples"}),flush=True)
