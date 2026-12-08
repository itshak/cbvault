#!/usr/bin/env python3
"""Same-machine paired A/A and A/B metadata/read measurements.
The native worker supplies allocation counts for unchanged native workloads.
The logical worker compares shared move/coverage signatures (full metadata
parity is checked by the separate typed fixtures).
"""
import argparse
import hashlib
import json
import os
import pathlib
import random
import statistics
import subprocess
import tempfile
import time
from importlib.machinery import SourceFileLoader

p = argparse.ArgumentParser()
p.add_argument("--tier",required=True)
p.add_argument("--fixtures",type=pathlib.Path,required=True)
p.add_argument("--base",type=pathlib.Path,required=True)
p.add_argument("--head",type=pathlib.Path,required=True)
p.add_argument("--report",type=pathlib.Path,required=True)
p.add_argument("--repetitions",type=int,default=30)
p.add_argument("--seed",type=int,default=19471)
p.add_argument("--previous",type=pathlib.Path)
p.add_argument("--rebuild",type=pathlib.Path)
p.add_argument("--diagnostic",action="store_true")
a=p.parse_args()
assert a.repetitions >= 5
native=SourceFileLoader("native_bench",str(pathlib.Path(__file__).with_name("native-bench.py"))).load_module()
manifest=json.loads(native.MANIFEST.read_text())["tiers"][a.tier]
rng=random.Random(a.seed)
arms={"A":a.base,"A2":a.base,"B":a.head}
report={"tier":a.tier,"repetitions":a.repetitions,"seed":a.seed,"cells":[]}
if a.diagnostic:
    assert a.previous and a.rebuild
    arms.update({"R":a.rebuild,"P":a.previous,"B2":a.head})
    cpus=sorted(os.sched_getaffinity(0))
    assert len(cpus)>=4
    report["cpu_affinity"]=cpus[:4]
    report["diagnostic"]=True
# The diagnostic uses the same executable path and argv[0] for each
# sequential launch. The selected bytes remain in distinct immutable
# files so inode/cache effects can still be observed explicitly.
launch_dir = tempfile.TemporaryDirectory(prefix="native-attribution-") if a.diagnostic else None
if a.diagnostic:
    report["exec_path_normalized"] = True
    report["control_binary_hashes"] = {
        k: {f: hashlib.file_digest((v/f).open("rb"),"sha256").hexdigest()
            for f in ("native_workload","metadata_projection_probe")}
        for k,v in arms.items()
    }
def measure(cmd, workers=1):
    if not a.diagnostic:
        return native.checked_json(cmd)
    root=pathlib.Path(launch_dir.name)
    slot=root/"worker"
    receipt=root/"resources"
    slot.symlink_to(pathlib.Path(cmd[0]).resolve())
    try:
        args=["/usr/bin/time","-f","%M %U %S %F %R %w %c","-o",str(receipt),
              "taskset","-c",",".join(map(str,cpus[:workers])),str(slot),
              *map(str,cmd[1:])]
        t=time.perf_counter()
        result=subprocess.run(args,capture_output=True,text=True,check=True)
        wall=time.perf_counter()-t
        data=json.loads(result.stdout)
        rss,user,system,major,minor,voluntary,involuntary=receipt.read_text().split()
        data.update(peak_rss_kib=int(rss),user_cpu_seconds=float(user),
                    system_cpu_seconds=float(system),major_faults=int(major),
                    minor_faults=int(minor),voluntary_switches=int(voluntary),
                    involuntary_switches=int(involuntary))
        return data,wall
    finally:
        slot.unlink()

def interval(x):
    values=sorted(statistics.median(rng.choices(x,k=len(x))) for _ in range(3000))
    return [values[75],values[2925]]
for ext in ("cbh","2cbh"):
    db=a.fixtures/(manifest["stem"]+"."+ext)
    sigs = {}
    for k in (arms if a.diagnostic else ("A","B")):
        v,_=measure([arms[k]/"metadata_projection_probe",db,manifest["games"],"logical-facts"])
        sigs[k]=tuple(v[f] for f in ("count","units","fingerprint"))
    assert len(set(sigs.values()))==1,(ext,sigs)
    report.setdefault("logical_facts",{})[ext]=sigs
    ops=("headers","broad","selective","random-moves","random-pgn","logical-owned") if a.diagnostic else ("headers","broad","selective","random-moves","random-pgn","logical-owned","metadata-score","metadata-date")
    for op in ops:
        for n in (1,4) if op in ("broad","selective") else (1,):
            special=op.startswith("metadata-") or op=="logical-owned"
            binary="metadata_projection_probe" if special else "native_workload"
            reference=None
            rows={k:[] for k in arms}
            orders=[]
            for i in range(-1,a.repetitions):
                order=list(arms);rng.shuffle(order)
                if i>=0:orders.append(order)
                for k in order:
                    cmd=[arms[k]/binary,db,manifest["games"],op]
                    if not special:cmd.append(n)
                    result,wall=measure(cmd,n)
                    sig=tuple(result[f] for f in ("count","units","fingerprint"))
                    if reference is None: reference=sig
                    assert sig==reference,(ext,op,k,sig,reference)
                    if not special:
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
            allocation_samples={}
            if a.diagnostic:
                # Scheduling-dependent allocations need a distribution, not
                # one baseline and one candidate observation.
                allocation_samples={k:[] for k in arms}
                for _ in range(16 if n==4 else 3):
                    order=list(arms);rng.shuffle(order)
                    for k in order:
                        cmd=[arms[k]/binary,db,manifest["games"],op]
                        if not special:cmd.append(n)
                        v,_=measure([*cmd,"--alloc"],n)
                        assert tuple(v[f] for f in ("count","units","fingerprint"))==reference
                        allocation_samples[k].append({m:v[m] for m in ("allocation_calls","allocation_bytes","peak_rss_kib") if m in v})
                for k,samples in allocation_samples.items():
                    statistics_by_arm[k]["allocation_calls"]=statistics.median(v["allocation_calls"] for v in samples)
                    if "allocation_bytes" in samples[0]:
                        statistics_by_arm[k]["allocation_bytes"]=statistics.median(v["allocation_bytes"] for v in samples)
            else:
                for k in ("A","B"):
                    cmd=[arms[k]/binary,db,manifest["games"],op]
                    if not special:cmd.append(n)
                    v,_=measure([*cmd,"--alloc"],n)
                    assert tuple(v[f] for f in ("count","units","fingerprint"))==reference
                    statistics_by_arm[k]["allocation_calls"]=v["allocation_calls"]
                    if "allocation_bytes" in v:
                        statistics_by_arm[k]["allocation_bytes"]=v["allocation_bytes"]
            report["cells"].append(dict(format=ext,op=op,threads=n,signature=reference,stats=statistics_by_arm,samples=rows,allocation_samples=allocation_samples,orders=orders))
            a.report.parent.mkdir(parents=True,exist_ok=True)
            a.report.write_text(json.dumps(report,indent=2)+"\n")
            print(ext,op,n,statistics_by_arm,flush=True)
