#!/usr/bin/env python3
"""Paired native manoeuvre membership/performance vs the original contributor PR."""
import argparse, hashlib, json, math, pathlib, random, statistics, subprocess, tempfile, time

p=argparse.ArgumentParser()
p.add_argument("--base",required=True,type=pathlib.Path)
p.add_argument("--candidate",required=True,type=pathlib.Path)
p.add_argument("--fixtures",required=True,type=pathlib.Path)
p.add_argument("--tier",required=True,choices=["rich","standard"])
p.add_argument("--report",required=True,type=pathlib.Path)
a=p.parse_args()
m=json.loads((pathlib.Path(__file__).parent/"native-manifest.json").read_text())["tiers"][a.tier]
rng=random.Random(37)
cases=[("retain-one-dense","a?????",1,1),("common-all","wPe2e4",0,4),("greek-gift","wB??h7xP+; bKg8h7xB; wN??g5",0,4)]
if a.tier=="rich":cases.append(("double-attack","aN????+frk",0,4))
rows=[]

def run(cli,db,steps,limit,threads):
    with tempfile.TemporaryDirectory() as temp:
        metrics=pathlib.Path(temp)/"metrics"
        cmd=["/usr/bin/time","-f","%U %S %M","-o",str(metrics),str(cli),"search",str(db),"--manoeuvre",steps,"--limit",str(limit),"--threads",str(threads),"--ids-only","--json"]
        start=time.perf_counter()
        proc=subprocess.run(cmd,capture_output=True,check=True)
        wall=(time.perf_counter()-start)*1000
        result=json.loads(proc.stdout)
        assert result["complete"] and result["failed"]==0
        assert result["records"]==m["games"]
        assert result["ids"]==sorted(set(result["ids"]))
        assert len(result["ids"])==min(result["matches"],limit) if limit else len(result["ids"])==result["matches"]
        user,sys,rss=map(float,metrics.read_text().split())
        ids_hash=hashlib.sha256(json.dumps(result["ids"],separators=(",",":")).encode()).hexdigest()
        return {"wallMs":wall,"cpuMs":1000*(user+sys),"rssKiB":int(rss),"matches":result["matches"],"idsSha256":ids_hash,
                "replayed":result["replayed"],"seconds":result["seconds"]}

for ext in ["cbh","2cbh"]:
    db=a.fixtures/f'{m["stem"]}.{ext}'
    for label,steps,limit,threads in cases:
        base=[];cand=[]
        for i in range(-1,7):
            pair={}
            for key in (("base","cand") if i%2==0 else ("cand","base")):
                pair[key]=run(a.base if key=="base" else a.candidate,db,steps,limit,threads)
            b,c=pair["base"],pair["cand"]
            assert (b["matches"],b["idsSha256"],b["replayed"])==(c["matches"],c["idsSha256"],c["replayed"]),(ext,label,b,c)
            if i>=0:base.append(b);cand.append(c)
        logs=[math.log(c["wallMs"]/b["wallMs"]) for b,c in zip(base,cand)]
        ratio=math.exp(statistics.mean(logs))
        boot=sorted(math.exp(statistics.mean(rng.choices(logs,k=len(logs)))) for _ in range(5000))
        row={"format":ext,"label":label,"steps":steps,"limit":limit,"threads":threads,"matches":cand[0]["matches"],"idsSha256":cand[0]["idsSha256"],
             "wallRatio":ratio,"ci95":[boot[125],boot[4874]],"baseMedianMs":statistics.median(x["wallMs"] for x in base),"candMedianMs":statistics.median(x["wallMs"] for x in cand),
             "baseP95Ms":max(x["wallMs"] for x in base),"candP95Ms":max(x["wallMs"] for x in cand),
             "baseMedianRssKiB":statistics.median(x["rssKiB"] for x in base),"candMedianRssKiB":statistics.median(x["rssKiB"] for x in cand),
             "rawBase":base,"rawCandidate":cand}
        rows.append(row);a.report.write_text(json.dumps({"tier":a.tier,"cells":rows},indent=2)+"\n")
        print(ext,label,"matches",row["matches"],"ratio",round(ratio,3),"RSS",row["baseMedianRssKiB"],row["candMedianRssKiB"],flush=True)
