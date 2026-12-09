#!/usr/bin/env python3
"""Same-machine paired A/A and A/B metadata/read measurements.
The native worker supplies allocation counts for unchanged native workloads.
The logical worker compares shared move/coverage signatures (full metadata
parity is checked by the separate typed fixtures).
"""
import argparse
import hashlib
import json
import pathlib
import random
import statistics
from importlib.machinery import SourceFileLoader

p = argparse.ArgumentParser()
p.add_argument("--tier",required=True)
p.add_argument("--fixtures",type=pathlib.Path,required=True)
p.add_argument("--base",type=pathlib.Path,required=True)
p.add_argument("--integration",type=pathlib.Path,required=True)
p.add_argument("--previous",type=pathlib.Path,required=True)
p.add_argument("--piece-facts",type=pathlib.Path,required=True)
p.add_argument("--name-cache",type=pathlib.Path,required=True)
p.add_argument("--report",type=pathlib.Path,required=True)
p.add_argument("--repetitions",type=int,default=30)
p.add_argument("--seed",type=int,default=19471)
a=p.parse_args()
assert a.repetitions >= 5
native=SourceFileLoader("native_bench",str(pathlib.Path(__file__).with_name("native-bench.py"))).load_module()
manifest=json.loads(native.MANIFEST.read_text())["tiers"][a.tier]
rng=random.Random(a.seed)
arms={"A":a.base,"A2":a.base,"I":a.integration,"P":a.previous,"B":a.piece_facts,"C":a.name_cache}
report={"tier":a.tier,"repetitions":a.repetitions,"seed":a.seed,"cells":[]}
def interval(x):
    values=sorted(statistics.median(rng.choices(x,k=len(x))) for _ in range(3000))
    return [values[75],values[2925]]
for ext in ("cbh",):
    db=a.fixtures/(manifest["stem"]+"."+ext)
    ops = ("broad","random-moves","position-root","position-e4")
    for op in ops:
        for n in (1,4) if op in ("broad","selective","stream-keys","position-root","position-e4") else (1,):
            special=op.startswith("metadata-") or op=="logical-owned"
            binary="metadata_projection_probe" if special else "native_workload"
            reference=None
            rows={k:[] for k in arms}
            for i in range(-1,a.repetitions):
                order=list(arms);rng.shuffle(order)
                for k in order:
                    cmd=[arms[k]/binary,db,manifest["games"],op]
                    if not special:cmd.append(n)
                    result,wall=native.checked_json(cmd)
                    sig=tuple(result[f] for f in ("count","units","fingerprint"))
                    if reference is None: reference=sig
                    assert sig==reference,(ext,op,k,sig,reference)
                    if op in manifest["workloads"]:
                        expected=manifest["workloads"][op]
                        assert sig==tuple(expected[f] for f in ("count","units","fingerprint"))
                    if i>=0: rows[k].append(dict(result,wall_seconds=wall))
            statistics_by_arm={}
            for k in arms:
                ratio=[r["seconds"]/max(b["seconds"],1e-12) for b,r in zip(rows["A"],rows[k])]
                statistics_by_arm[k]=dict(median_seconds=statistics.median(r["seconds"] for r in rows[k]),
                    paired_ratio=statistics.median(ratio),ci95=interval(ratio),
                    median_p95_ns=statistics.median(r["p95_ns"] for r in rows[k]),
                    median_p99_ns=statistics.median(r["p99_ns"] for r in rows[k]))
            for k in ("A","I","P","B","C"):
                cmd=[arms[k]/binary,db,manifest["games"],op]
                if not special:cmd.append(n)
                v,_=native.checked_json([*cmd,"--alloc"])
                assert tuple(v[f] for f in ("count","units","fingerprint"))==reference
                statistics_by_arm[k]["allocation_calls"]=v["allocation_calls"]
                if "allocation_bytes" in v:
                    statistics_by_arm[k]["allocation_bytes"]=v["allocation_bytes"]
            attribution={}
            for k in ("B","C"):
                ratio=[r["seconds"]/max(b["seconds"],1e-12) for b,r in zip(rows["P"],rows[k])]
                attribution[k+"_vs_P"]=dict(ratio=statistics.median(ratio),ci95=interval(ratio))
            ratio=[r["seconds"]/max(b["seconds"],1e-12) for b,r in zip(rows["I"],rows["P"])]
            attribution["P_vs_I"]=dict(ratio=statistics.median(ratio),ci95=interval(ratio))
            report["cells"].append(dict(format=ext,op=op,threads=n,signature=reference,stats=statistics_by_arm,attribution=attribution,samples=rows))
            a.report.parent.mkdir(parents=True,exist_ok=True)
            a.report.write_text(json.dumps(report,indent=2)+"\n")
            print(ext,op,n,statistics_by_arm,attribution,flush=True)
