"""Scope-only native membership experiment; same full result and count oracle."""
import argparse
import hashlib
import json
import pathlib
import random
import statistics
import subprocess
import tempfile

p=argparse.ArgumentParser()
p.add_argument("--tier",required=True)
p.add_argument("--fixtures",type=pathlib.Path,required=True)
p.add_argument("--base",type=pathlib.Path,required=True)
p.add_argument("--head",type=pathlib.Path,required=True)
p.add_argument("--report",type=pathlib.Path,required=True)
p.add_argument("--repetitions",type=int,default=30)
p.add_argument("--seed",type=int,default=19471)
a=p.parse_args()
assert a.repetitions>=30
m=json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][a.tier]
arms={"A":a.base,"A2":a.base,"B":a.head}
rng=random.Random(a.seed)
report={"tier":a.tier,"seed":a.seed,"repetitions":a.repetitions,"cells":[],"accepted":False}
def boot(ratios):
    values=sorted(statistics.median(rng.choices(ratios,k=len(ratios))) for _ in range(5000))
    return [values[125],values[4875]]
def run(arm,db,mode,case):
    with tempfile.TemporaryDirectory() as d:
        f=pathlib.Path(d)/"rss"
        out=subprocess.check_output(["/usr/bin/time","-f","%M","-o",str(f),str(arms[arm]/"annotation_query_workload"),str(db),mode,case])
        first,_,ids=out.partition(b"\n")
        elapsed,count_elapsed,count,*diagnostics=first.decode().split("\t")
        return {"seconds":float(elapsed),"count_seconds":float(count_elapsed),"count":int(count),
                "diagnostics":diagnostics,"fingerprint":hashlib.sha256(ids).hexdigest(),
                "rss_kib":int(f.read_text())}
for ext in ("cbh","2cbh"):
    db=a.fixtures/(m["stem"]+"."+ext)
    for mode in ("mapped","positioned"):
        for case in ("mainline","variation","not_variation","mainline_text","whole_word","record","annotation_or_material"):
            rows={k:[] for k in arms}
            sig=None
            for i in range(-1,a.repetitions):
                order=list(arms);rng.shuffle(order)
                for arm in order:
                    r=run(arm,db,mode,case)
                    identity=(r["count"],r["fingerprint"])
                    if sig is None:sig=identity
                    assert identity==sig,(ext,mode,case,arm,sig,identity)
                    if i>=0:rows[arm].append(r)
            stats={}
            for k,vs in rows.items():
                stats[k]={}
                for metric in ("seconds","count_seconds"):
                    rs=[v[metric]/b[metric] for v,b in zip(vs,rows["A"])]
                    stats[k][metric]={"median_ratio":statistics.median(rs),"ci95":boot(rs)}
                stats[k]["rss_kib"]=statistics.median(v["rss_kib"] for v in vs)
            report["cells"].append(dict(format=ext,mode=mode,case=case,signature=sig,stats=stats,samples=rows))
            a.report.parent.mkdir(parents=True,exist_ok=True)
            a.report.write_text(json.dumps(report,indent=2)+"\n")
            print(ext,mode,case,stats,flush=True)
report["flags"]=[(c["format"],c["mode"],c["case"],metric) for c in report["cells"]
                 for metric in ("seconds","count_seconds") if c["stats"]["B"][metric]["ci95"][0]>1]
report["inconclusive"]=[(c["format"],c["mode"],c["case"],metric) for c in report["cells"]
                 for metric in ("seconds","count_seconds") if c["stats"]["B"][metric]["ci95"][0]<=1<c["stats"]["B"][metric]["ci95"][1]]
a.report.write_text(json.dumps(report,indent=2)+"\n")
assert len(report["cells"])==28
if report["flags"]:
    raise SystemExit("Unresolved scope transfer latency flags: "+str(report["flags"]))
