#!/usr/bin/env python3
"""Bounded causal five-arm repeated diagnostic of unchanged manoeuvre workload."""
import argparse, hashlib, json, math, pathlib, random, statistics, subprocess, tempfile, time

p=argparse.ArgumentParser()
for k in ("base","annotator","tulio","candidate","fixtures","report"):
    p.add_argument("--"+k,required=True,type=pathlib.Path)
a=p.parse_args()
m=json.loads((pathlib.Path(__file__).parent/"native-manifest.json").read_text())["tiers"]["rich"]
cases=[
    ("2cbh-dense","2cbh","a?????",1,1,False),
    ("2cbh-dense-positioned","2cbh","a?????",1,1,True),
    ("cbh-dense","cbh","a?????",1,1,False),
    ("2cbh-rare-control","2cbh","wB??h7xP+; bKg8h7xB; wN??g5",0,4,False),
]
arms=["base-A","base-B","annotator","tulio","candidate"]
paths={"base-A":a.base,"base-B":a.base,"annotator":a.annotator,"tulio":a.tulio,"candidate":a.candidate}
rng=random.Random(20270101)
rows=[]
def run(exe,db,steps,limit,threads,positioned):
    with tempfile.TemporaryDirectory() as d:
        met=pathlib.Path(d)/"metrics"
        cmd=["/usr/bin/time","-f","%U %S %M %F %R","-o",str(met),str(exe),"search",str(db),
             "--manoeuvre",steps,"--limit",str(limit),"--threads",str(threads),"--ids-only","--json"]
        if positioned:cmd.append("--no-mmap")
        t=time.perf_counter()
        out=json.loads(subprocess.check_output(cmd,timeout=90))
        wall=(time.perf_counter()-t)*1000
        assert out["complete"] and out["failed"]==0 and out["records"]==m["games"]
        ids=out["ids"]
        assert ids==sorted(set(ids)) and len(ids)==(min(out["matches"],limit) if limit else out["matches"])
        user,sys,rss,major,minor=map(float,met.read_text().split())
        return dict(wallMs=wall,cpuMs=(user+sys)*1000,rssKiB=int(rss),majorFaults=int(major),minorFaults=int(minor),
                    matches=out["matches"],idsSha256=hashlib.sha256(json.dumps(ids,separators=(",",":")).encode()).hexdigest(),
                    replayed=out["replayed"],seconds=out["seconds"])
def signature(r):return r["matches"],r["idsSha256"],r["replayed"]
for label,ext,steps,limit,threads,positioned in cases:
    db=a.fixtures/f'{m["stem"]}.{ext}'
    rounds=[]
    # Every arm occupies every serial position three times; alternate
    # direction by cycle. Two separate A observations expose noise.
    for i in range(-1,15):
        order=arms[i%5:]+arms[:i%5]
        if (i//5)%2:order=order[::-1]
        measured={k:run(paths[k],db,steps,limit,threads,positioned) for k in order}
        assert len({signature(r) for r in measured.values()})==1
        if i>=0:rounds.append({"order":order,"samples":measured})
    baseline="base-A"
    comparisons=[]
    for arm in arms[1:]:
        ratios=[math.log(r["samples"][arm]["wallMs"]/r["samples"][baseline]["wallMs"]) for r in rounds]
        bootstrap=sorted(math.exp(s) for s in (statistics.mean(rng.choices(ratios,k=len(ratios))) for _ in range(5000)))
        med=lambda k,metric:statistics.median(r["samples"][k][metric] for r in rounds)
        comparisons.append(dict(arm=arm,wallRatio=math.exp(statistics.mean(ratios)),ci95=[bootstrap[125],bootstrap[4874]],
                                oldMedianMs=med(baseline,"wallMs"),newMedianMs=med(arm,"wallMs"),
                                oldObservedMaxMs=max(r["samples"][baseline]["wallMs"] for r in rounds),
                                newObservedMaxMs=max(r["samples"][arm]["wallMs"] for r in rounds),
                                oldMedianCpuMs=med(baseline,"cpuMs"),newMedianCpuMs=med(arm,"cpuMs"),
                                oldMedianRssKiB=med(baseline,"rssKiB"),newMedianRssKiB=med(arm,"rssKiB")))
    rows.append(dict(case=label,format=ext,limit=limit,threads=threads,positioned=positioned,rawRounds=rounds,comparisons=comparisons))
    a.report.write_text(json.dumps({"tier":"rich","cells":rows},indent=2)+"\n")
    print(label,[(c["arm"],round(c["wallRatio"],3)) for c in comparisons],flush=True)
