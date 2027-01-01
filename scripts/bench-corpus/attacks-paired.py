#!/usr/bin/env python3
"""Exact ordered membership and bounded paired native measurements (public corpus)."""
import argparse, hashlib, json, math, pathlib, random, statistics, subprocess, tempfile, time

p=argparse.ArgumentParser()
for k in ("base","contributor","candidate","fixtures","report"):
    p.add_argument("--"+k,required=True,type=pathlib.Path)
p.add_argument("--tier",choices=("smoke","rich"),required=True)
a=p.parse_args()
manifest=json.loads((pathlib.Path(__file__).parent/"native-manifest.json").read_text())["tiers"][a.tier]
rng=random.Random(20270101)
cases=[
    ("existing-metadata","base",["--year","1800-2100"],1,4),
    ("existing-dense-manoeuvre","base",["--manoeuvre","a?????"],1,1),
    ("existing-dense-positioned","base",["--manoeuvre","a?????","--no-mmap"],1,1),
    ("existing-rare-manoeuvre","base",["--manoeuvre","wB??h7xP+; bKg8h7xB; wN??g5"],0,4),
    ("initial-witness","contributor",["--attacked","wNb1","--defended-by","R"],1,1),
    ("rare-battery","contributor",["--attacked","bN","--attacked-by","RB","--defended-by","P"],0,4),
    ("exact","contributor",["--attacked","wQ","--attacked-by","N","--attack-exact"],0,1),
    ("wildcard","contributor",["--attacked","bPf7","--attacked-by","***","--defended-by","K"],0,4),
    ("variations-positioned","contributor",["--attacked","bN","--attacked-by","RB","--include-variations","--no-mmap"],0,4),
    ("combined","contributor",["--attacked","bP","--attacked-by","P","--manoeuvre","wPe2e4"],1,4),
]
rows=[]
def run(cli,db,args,limit,threads):
    with tempfile.TemporaryDirectory() as d:
        metrics=pathlib.Path(d)/"metrics"
        cmd=["/usr/bin/time","-f","%U %S %M","-o",str(metrics),str(cli),"search",str(db),
             *args,"--limit",str(limit),"--threads",str(threads),"--ids-only","--json"]
        start=time.perf_counter()
        proc=subprocess.run(cmd,capture_output=True,check=True,timeout=180)
        wall=(time.perf_counter()-start)*1000
        result=json.loads(proc.stdout)
        assert result["complete"] and result["failed"]==0 and result["records"]==manifest["games"]
        ids=result["ids"]
        assert ids==sorted(set(ids))
        assert len(ids)==(min(result["matches"],limit) if limit else result["matches"])
        user,sys,rss=map(float,metrics.read_text().split())
        return {"wallMs":wall,"cpuMs":1000*(user+sys),"rssKiB":int(rss),
                "matches":result["matches"],"idsSha256":hashlib.sha256(json.dumps(ids,separators=(",",":")).encode()).hexdigest(),
                "replayed":result["replayed"],"seconds":result["seconds"]}

# Existing help and feature absence/extension are separately exact.
help_cmd=lambda exe:subprocess.check_output([str(exe),"search","--help"])
assert help_cmd(a.base)==help_cmd(a.contributor)==help_cmd(a.candidate)
for ext in ("cbh","2cbh"):
    db=a.fixtures/f'{manifest["stem"]}.{ext}'
    for label,baseline,args,limit,threads in cases:
        base=getattr(a,baseline); pairs=[]
        causal_control=ext=="2cbh" and label in ("existing-dense-manoeuvre","existing-dense-positioned")
        # Predeclared 15 balanced rounds for the actually observed residual,
        # including a repeated identical base executable (A/A noise control).
        n=15 if causal_control else 7
        for i in range(-1,n):
            pair={}
            if causal_control:
                arms=["old","repeatBase","new"]
                order=arms[i%3:]+arms[:i%3]
                if (i//3)%2:order=order[::-1]
            else:
                order=("old","new") if i%2==0 else ("new","old")
            for key in order:
                pair[key]=run(a.candidate if key=="new" else base,db,args,limit,threads)
            sig=lambda r:tuple(r[k] for k in ("matches","idsSha256","replayed"))
            assert len({sig(v) for v in pair.values()})==1,(ext,label,pair)
            if i>=0:
                pair["order"]=list(order)
                pairs.append(pair)
        logs=[math.log(x["new"]["wallMs"]/x["old"]["wallMs"]) for x in pairs]
        boots=sorted(math.exp(statistics.mean(rng.choices(logs,k=len(logs)))) for _ in range(5000))
        med=lambda side,metric: statistics.median(x[side][metric] for x in pairs)
        row={"format":ext,"case":label,"baseline":baseline,"args":args,"limit":limit,
             "threads":threads,"matches":pairs[0]["new"]["matches"],"idsSha256":pairs[0]["new"]["idsSha256"],
             "wallRatio":math.exp(statistics.mean(logs)),"ci95":[boots[125],boots[4874]],
             "oldMedianMs":med("old","wallMs"),"newMedianMs":med("new","wallMs"),
             "oldObservedMaxMs":max(x["old"]["wallMs"] for x in pairs),"newObservedMaxMs":max(x["new"]["wallMs"] for x in pairs),
             "oldMedianRssKiB":med("old","rssKiB"),"newMedianRssKiB":med("new","rssKiB"),"rawPairs":pairs,
             "pairedSamples":len(pairs)}
        if causal_control:
            aa=[math.log(x["repeatBase"]["wallMs"]/x["old"]["wallMs"]) for x in pairs]
            aa_boot=sorted(math.exp(statistics.mean(rng.choices(aa,k=len(aa)))) for _ in range(5000))
            row["baseControlRatio"]=math.exp(statistics.mean(aa))
            row["baseControlCi95"]=[aa_boot[125],aa_boot[4874]]
        rows.append(row)
        a.report.write_text(json.dumps({"tier":a.tier,"cells":rows},indent=2)+"\n")
        print(ext,label,row["matches"],round(row["wallRatio"],3),flush=True)
assert len(rows)==2*len(cases)
# Timing is a reviewed guard, not an automatic acceptance based on tiny samples.
# Explicitly surface all intervals, tails, and memory changes for independent review.
