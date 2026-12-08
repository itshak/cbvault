#!/usr/bin/env python3
"""Hosted, normalized single-change comparisons. Diagnostic only."""
import argparse, hashlib, json, os, pathlib, random, statistics, subprocess, tempfile
from importlib.machinery import SourceFileLoader
p=argparse.ArgumentParser()
p.add_argument("--tier",required=True)
p.add_argument("--fixtures",type=pathlib.Path,required=True)
p.add_argument("--bins",type=pathlib.Path,required=True)
p.add_argument("--seed",type=int,required=True)
p.add_argument("--report",type=pathlib.Path,required=True)
a=p.parse_args()
native=SourceFileLoader("native_bench",str(pathlib.Path(__file__).with_name("native-bench.py"))).load_module()
m=json.loads(native.MANIFEST.read_text())["tiers"][a.tier]
rng=random.Random(a.seed)
arms={"A":"base","A2":"base","B":"head","B2":"head","W":"walk","E":"emit"}
report={"tier":a.tier,"seed":a.seed,"repetitions":40,"cells":[],"hashes":{k:hashlib.file_digest((a.bins/v).open("rb"),"sha256").hexdigest() for k,v in arms.items()}}
cpu=min(os.sched_getaffinity(0))
report["cpu"]=cpu
def measure(slot,arm,db,op,alloc=False):
    slot.symlink_to((a.bins/arms[arm]).resolve())
    try:
        cmd=["taskset","-c",str(cpu),str(slot),str(db),str(m["games"]),op,"1"]
        if alloc:cmd.append("--alloc")
        return json.loads(subprocess.check_output(cmd,text=True))
    finally:slot.unlink()
def summarize(values):
    return {"median":statistics.median(values),"ci95":sorted(statistics.median(rng.choices(values,k=len(values))) for _ in range(4000))[100:3900:3799]}
with tempfile.TemporaryDirectory() as td:
    slot=pathlib.Path(td)/"worker"
    for ext in ("cbh","2cbh"):
        db=a.fixtures/(m["stem"]+"."+ext)
        for op in ("random-moves","random-pgn","random-pgn-noann","stream-keys"):
            samples={k:[] for k in arms}
            reference=None
            for i in range(-1,40):
                order=list(arms);rng.shuffle(order)
                for k in order:
                    r=measure(slot,k,db,op)
                    sig=tuple(r[f] for f in ("count","units","fingerprint"))
                    if reference is None:reference=sig
                    assert sig==reference,(ext,op,k,sig,reference)
                    if op in m["workloads"]:assert sig==tuple(m["workloads"][op][f] for f in ("count","units","fingerprint"))
                    if i>=0:samples[k].append(r)
            contrasts={}
            for x,y in [("A2","A"),("B2","B"),("B","A"),("W","B"),("E","B"),("W","A"),("E","A")]:
                contrasts[x+"_vs_"+y]=summarize([r["seconds"]/s["seconds"] for r,s in zip(samples[x],samples[y])])
            allocs={k:[] for k in arms}
            for _ in range(5):
                order=list(arms);rng.shuffle(order)
                for k in order:
                    r=measure(slot,k,db,op,True)
                    assert tuple(r[f] for f in ("count","units","fingerprint"))==reference
                    allocs[k].append(r["allocation_calls"])
            report["cells"].append(dict(format=ext,op=op,signature=reference,contrasts=contrasts,samples=samples,allocations=allocs))
            a.report.write_text(json.dumps(report,indent=2)+"\n")
            print(ext,op,contrasts,flush=True)
