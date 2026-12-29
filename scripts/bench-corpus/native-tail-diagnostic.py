#!/usr/bin/env python3
"""One bounded diagnostic of the three observed native p95 misses.

Final is the unchanged qualified candidate. Repin-only is the previously
admitted prechecked source with exact final registry lock/manifests; neither
baseline may be published. Final A/B labels use the same executable.
"""
import argparse, importlib.util, json, math, pathlib, random, statistics, tempfile
p=argparse.ArgumentParser()
for flag in ("fixtures","published","prechecked","repin","final","report"):
    p.add_argument("--"+flag,required=True,type=pathlib.Path)
p.add_argument("--cell",required=True,choices=["rich-x64-classic-positioned","rich-arm-modern-mapped","standard-x64-classic-mapped"])
a=p.parse_args()
cells={"rich-x64-classic-positioned":("rich","cbh",4,False),"rich-arm-modern-mapped":("rich","2cbh",1,True),"standard-x64-classic-mapped":("standard","cbh",1,True)}
tier,ext,threads,mapped=cells[a.cell]
here=pathlib.Path(__file__).resolve().parent
spec=importlib.util.spec_from_file_location("native_emit",here/"native-emission-paired.py")
mod=importlib.util.module_from_spec(spec);spec.loader.exec_module(mod)
manifest=json.loads((here/"native-manifest.json").read_text())[ "tiers"][tier]
for name,info in manifest["members"].items():
    path=a.fixtures/name
    assert path.stat().st_size==info["bytes"] and mod.sha256_file(path)==info["sha256"]
labels=["published","prechecked","repin","final_a","final_b"]
binaries=dict(published=a.published,prechecked=a.prechecked,repin=a.repin,final_a=a.final,final_b=a.final)
rng=random.Random(20261229);rng.shuffle(labels)
pairs=[("published","final_a"),("published","prechecked"),("prechecked","repin"),("repin","final_a"),("final_a","final_b")]
samples=[];all_runs=[]
def summary():
    rows=[]
    for base,cand in pairs:
        b=[x["runs"][base] for x in samples];c=[x["runs"][cand] for x in samples]
        if not b:continue
        ratios=[math.log(y["wall_ms"]/x["wall_ms"]) for x,y in zip(b,c)]
        boot_rng=random.Random(29)
        boot=sorted(math.exp(statistics.mean(boot_rng.choices(ratios,k=len(ratios)))) for _ in range(5000))
        metric=lambda r,k:statistics.median(x[k] for x in r)
        p95=lambda r:sorted(x["wall_ms"] for x in r)[math.ceil(.95*len(r))-1]
        rows.append(dict(base=base,candidate=cand,wall_ratio=math.exp(statistics.mean(ratios)),ci95=[boot[125],boot[4874]],median_wall_ratio=metric(c,"wall_ms")/metric(b,"wall_ms"),p95_wall_ratio=p95(c)/p95(b),median_cpu_ratio=metric(c,"cpu_ms")/metric(b,"cpu_ms"),median_rss_ratio=metric(c,"peak_rss_kib")/metric(b,"peak_rss_kib"),base_median_ms=metric(b,"wall_ms"),candidate_median_ms=metric(c,"wall_ms")))
    a.report.write_text(json.dumps(dict(cell=a.cell,blocks=len(samples),expected_sha256=manifest["export_sha256"][ext],games=manifest["games"],comparisons=rows,raw=all_runs),indent=2)+"\n")
with tempfile.TemporaryDirectory(prefix="cbvault-tail-",dir=a.fixtures.parent) as t:
    out=pathlib.Path(t)/"out.pgn"
    for i in range(-1,10):
        # Each label occurs exactly twice at each block position over ten
        # measured blocks; second cycle reversed. One whole block warm-up.
        r=i%5
        order=labels[r:]+labels[:r]
        if i>=5:order=list(reversed(order))
        block={"index":i,"order":order,"runs":{}}
        for label in order:
            result=mod.run_measured(binaries[label],a.fixtures/f'{manifest["stem"]}.{ext}',out,threads,mapped)
            assert result["sha256"]==manifest["export_sha256"][ext] and result["games"]==manifest["games"] and result["failures"]==0
            block["runs"][label]=result
        all_runs.append(block)
        if i>=0:samples.append(block)
        summary()
        print(a.cell,i,"exact full export verified",flush=True)
