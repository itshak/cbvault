"""Diagnostic classifications, never a waiver of the normal release gate."""
import json
import sys
from pathlib import Path
p=Path(sys.argv[1])
d=json.loads(p.read_text())
assert d["diagnostic"] and d["exec_path_normalized"] and d["repetitions"]>=40
assert len(d["cells"])==16
out=[]
for c in d["cells"]:
    s=c["stats"]
    assert set(s)=={"A","A2","R","P","B","B2"}
    row={"format":c["format"],"op":c["op"],"threads":c["threads"]}
    row["ratios"]={k:{"median":v["paired_ratio"],"ci95":v["ci95"]} for k,v in s.items()}
    row["same_binary_control_flags"]=["A2"] if s["A2"]["ci95"][0]>1 or s["A2"]["ci95"][1]<1 else []
    row["rebuild_effect"]=s["R"]["ci95"][0]>1 or s["R"]["ci95"][1]<1
    row["candidate_flag"]=s["B"]["ci95"][0]>1
    row["previous_flag"]=s["P"]["ci95"][0]>1
    row["allocation_ranges"]={k:[min(v["allocation_calls"] for v in vs),max(v["allocation_calls"] for v in vs)] for k,vs in c["allocation_samples"].items()}
    # B2 shares the B binary: compare per-round timing directly, not vs A.
    import random,statistics
    rng=random.Random(127)
    ratios=[x["seconds"]/y["seconds"] for x,y in zip(c["samples"]["B2"],c["samples"]["B"])]
    boot=sorted(statistics.median(rng.choices(ratios,k=len(ratios))) for _ in range(4000))
    row["B2_vs_B"]={"median":statistics.median(ratios),"ci95":[boot[100],boot[3899]]}
    if boot[100]>1 or boot[3899]<1:
        row["same_binary_control_flags"].append("B2")
    row["direct_contrasts"]={}
    for a,b in (("B","P"),("B","R"),("B2","R"),("B2","A"),("R","A"),("A2","A")):
        rs=[x["seconds"]/y["seconds"] for x,y in zip(c["samples"][a],c["samples"][b])]
        vals=sorted(statistics.median(rng.choices(rs,k=len(rs))) for _ in range(4000))
        row["direct_contrasts"][a+"_vs_"+b]={"median":statistics.median(rs),"ci95":[vals[100],vals[3899]]}
    row["resources"]={k:{m:statistics.median(v[m] for v in vs)
        for m in ("user_cpu_seconds","system_cpu_seconds","major_faults","minor_faults","voluntary_switches","involuntary_switches","peak_rss_kib")} for k,vs in c["samples"].items()}
    out.append(row)
p.with_name("attribution.json").write_text(json.dumps({"accepted":False,"cells":out},indent=2)+"\n")
print(json.dumps(out,indent=2))
