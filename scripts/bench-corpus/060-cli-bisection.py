#!/usr/bin/env python3
"""Exact historical CLI workloads, randomized paired samples and A/A control."""
import argparse, hashlib, json, pathlib, random, statistics, subprocess, tempfile, time
p=argparse.ArgumentParser()
for n in ("base","head","fixtures","report"):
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
arms={"A":a.base,"A2":a.base,"B":a.head}
report={"tier":a.tier,"seed":a.seed,"repetitions":30,"cells":[],"flags":[],"aa_drift":[],"inconclusive":[]}
def interval(values):
    v=sorted(statistics.median(rng.choices(values,k=len(values))) for _ in range(3000))
    return [v[75],v[2925]]
def run(bin, db, mode, case):
    with tempfile.TemporaryDirectory() as tmp:
        rss=pathlib.Path(tmp)/"rss"
        cmd=[str(bin),"search",str(db),*cases[case],"--threads","4","--ids-only","--limit","0","--json"]
        if mode=="positioned":cmd.append("--no-mmap")
        started=time.perf_counter_ns()
        out=subprocess.run(["/usr/bin/time","-f","%M","-o",str(rss),*cmd],check=True,capture_output=True,text=True)
        wall_seconds=(time.perf_counter_ns()-started)/1e9
        r=json.loads(out.stdout)
        ids=tuple(r.pop("ids"))
        assert r["complete"] and r["failed"]==0 and r["matches"]==len(ids)
        assert all(x<y for x,y in zip(ids,ids[1:]))
        return ids,{"seconds":r["seconds"],"wall_seconds":wall_seconds,"outside_timed_search_seconds":wall_seconds-r["seconds"],"rss_kib":int(rss.read_text())}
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
                              "rss_ratio":statistics.median(rss),"rss_ci95":interval(rss),
                              "median_seconds":statistics.median(x["seconds"] for x in rows[k]),
                              "median_wall_seconds":statistics.median(x["wall_seconds"] for x in rows[k]),
                              "median_outside_timed_search_seconds":statistics.median(x["outside_timed_search_seconds"] for x in rows[k])}
                for metric in ("ci95","rss_ci95"):
                    if stats["B"][metric][0]>1:report["flags"].append([key,metric,stats["B"][metric]])
                    elif stats["B"][metric][1]>1:report["inconclusive"].append([key,metric,stats["B"][metric]])
                    if not stats["A2"][metric][0]<=1<=stats["A2"][metric][1]:report["aa_drift"].append([key,metric,stats["A2"][metric]])
                report["cells"].append({"key":key,"count":len(expected),"sha256":hashlib.sha256(b"".join(i.to_bytes(8,"little") for i in expected)).hexdigest(),"stats":stats,"samples":rows,"orders":orders})
                print(key,len(expected),stats["B"],flush=True)
    assert len(report["cells"])==16
finally:
    a.report.parent.mkdir(parents=True,exist_ok=True)
    a.report.write_text(json.dumps(report,indent=2)+"\n")
if report["flags"]:raise SystemExit("Historical CLI performance regression flags: "+str(report["flags"]))
