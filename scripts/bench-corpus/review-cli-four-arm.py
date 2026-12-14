#!/usr/bin/env python3
"""Exact historical CLI workloads, randomized paired samples and A/A control."""
import argparse, hashlib, json, pathlib, random, statistics, subprocess, tempfile
p=argparse.ArgumentParser()
for n in ("base","previous","head","fixtures","report"):
    p.add_argument("--"+n,type=pathlib.Path,required=True)
p.add_argument("--tier",choices=("smoke","rich"),required=True)
p.add_argument("--seed",type=int,required=True)
a=p.parse_args()
manifest=json.loads(pathlib.Path(__file__).with_name("native-manifest.json").read_text())["tiers"][a.tier]
cases={
    "metadata":["--elo","2200-","--elo-mode","both"],
    "material":["--white-material","Q0 R1 B0 N0","--black-material","Q0 R1 B0 N0"],
    "position":["--look-for","Bh7","--mirror","hv","--length","2"],
    "combined":["--look-for","Bh7","--white-material","Q0 R1 B0 N0","--black-material","Q0 R1 B0 N0"],
}
rng=random.Random(a.seed)
arms={"A":a.base,"A2":a.base,"P":a.previous,"R":a.head}
report={"tier":a.tier,"seed":a.seed,"repetitions":30,"cells":[],"flags":[],"previous_flags":[],"aa_drift":[],"inconclusive":[]}
def interval(values):
    v=sorted(statistics.median(rng.choices(values,k=len(values))) for _ in range(3000))
    return [v[75],v[2925]]
def run(bin, db, mode, case):
    with tempfile.TemporaryDirectory() as tmp:
        rss=pathlib.Path(tmp)/"rss"
        cmd=[str(bin),"search",str(db),*cases[case],"--threads","4","--ids-only","--limit","0","--json"]
        if mode=="positioned":cmd.append("--no-mmap")
        out=subprocess.run(["/usr/bin/time","-f","%M","-o",str(rss),*cmd],check=True,capture_output=True,text=True)
        r=json.loads(out.stdout)
        ids=tuple(r.pop("ids"))
        assert r["complete"] and r["failed"]==0 and r["matches"]==len(ids)
        assert all(x<y for x,y in zip(ids,ids[1:]))
        return ids,{"seconds":r["seconds"],"rss_kib":int(rss.read_text())}
try:
    parity={}
    for fmt in ("cbh","2cbh"):
        db=a.fixtures/(manifest["stem"]+"."+fmt)
        for mode in ("mapped","positioned"):
            for case in cases:
                key=[fmt,mode,case]
                rows={k:[] for k in arms}
                orders=[]
                expected=None
                for i in range(-1,30):
                    order=list(arms);rng.shuffle(order)
                    if i>=0:orders.append(order)
                    for k in order:
                        ids,row=run(arms[k],db,mode,case)
                        if expected is None:expected=ids
                        assert ids==expected,(key,k,"ordered IDs")
                        if i>=0:rows[k].append(row)
                if (fmt,case) in parity:assert parity[fmt,case]==expected,(key,"I/O parity")
                parity[fmt,case]=expected
                stats={}
                for k in arms:
                    ratios=[x["seconds"]/max(y["seconds"],1e-12) for x,y in zip(rows[k],rows["A"])]
                    rss=[x["rss_kib"]/max(y["rss_kib"],1) for x,y in zip(rows[k],rows["A"])]
                    stats[k]={"ratio":statistics.median(ratios),"ci95":interval(ratios),
                              "rss_ratio":statistics.median(rss),"rss_ci95":interval(rss)}
                stats["R_over_P"] = {
                    "ci95": interval([x["seconds"]/max(y["seconds"],1e-12) for x,y in zip(rows["R"],rows["P"])]),
                    "rss_ci95": interval([x["rss_kib"]/max(y["rss_kib"],1) for x,y in zip(rows["R"],rows["P"])])
                }
                for metric in ("ci95","rss_ci95"):
                    if stats["P"][metric][0]>1:report["previous_flags"].append([key,metric,stats["P"][metric]])
                    if stats["R"][metric][0]>1:report["flags"].append([key,metric,stats["R"][metric]])
                    elif stats["R"][metric][1]>1:report["inconclusive"].append([key,metric,stats["R"][metric]])
                    if not stats["A2"][metric][0]<=1<=stats["A2"][metric][1]:report["aa_drift"].append([key,metric,stats["A2"][metric]])
                report["cells"].append({"key":key,"count":len(expected),"sha256":hashlib.sha256(b"".join(i.to_bytes(8,"little") for i in expected)).hexdigest(),"stats":stats,"samples":rows,"orders":orders})
                print(key,len(expected),stats["R"],stats["R_over_P"],flush=True)
    assert len(report["cells"])==16
finally:
    a.report.parent.mkdir(parents=True,exist_ok=True)
    a.report.write_text(json.dumps(report,indent=2)+"\n")
if report["flags"]:raise SystemExit("Historical CLI performance regression flags: "+str(report["flags"]))
