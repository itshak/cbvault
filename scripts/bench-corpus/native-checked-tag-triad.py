#!/usr/bin/env python3
"""Qualification only: paired published v0.9.1 / pure Core 0.4 / checked legacy Core.
Uses the audited existing native fixture and measured CLI execution; no private inputs.
"""
import argparse
import hashlib
import importlib.util
import itertools
import json
import math
from pathlib import Path
import random
import statistics
import tempfile

path = Path(__file__).with_name('native-emission-paired.py')
spec = importlib.util.spec_from_file_location('native_emission_paired',path)
bench = importlib.util.module_from_spec(spec)
spec.loader.exec_module(bench)

def main():
    p=argparse.ArgumentParser()
    p.add_argument('--tier',choices=['smoke','rich','standard'],required=True)
    p.add_argument('--fixtures',type=Path,required=True)
    for arm in ['published','repin','checked']:
        p.add_argument('--'+arm+'-cli',type=Path,required=True)
    p.add_argument('--report',type=Path,required=True)
    p.add_argument('--out-dir',type=Path,required=True)
    p.add_argument('--repetitions',type=int,default=7)
    a=p.parse_args();assert a.repetitions>=7
    manifest=json.loads(Path(__file__).with_name('native-manifest.json').read_text())['tiers'][a.tier]
    for name,info in manifest['members'].items():
        f=a.fixtures/name;assert f.stat().st_size==info['bytes'];assert bench.sha256_file(f)==info['sha256']
    stem=manifest['stem'];games=manifest['games']
    cells=[(ext,t,m) for ext in ('cbh','2cbh') for t,m in [(1,True),(4,True),(4,False)]]
    if a.tier=='standard':cells += [(ext,8,True) for ext in ('cbh','2cbh')]
    arms={'published':a.published_cli,'repin':a.repin_cli,'checked':a.checked_cli}
    perms=list(itertools.permutations(arms));rng=random.Random(20261229)
    a.report.parent.mkdir(parents=True,exist_ok=True);summary={'tier':a.tier,'games':games,'repetitions':a.repetitions,'cells':[]}
    def save():a.report.write_text(json.dumps(summary,indent=2)+'\n')
    def compare(raw,base,cand):
        b=[x['wall_ms'] for x in raw[base]];c=[x['wall_ms'] for x in raw[cand]]
        logs=[math.log(y/x) for x,y in zip(b,c)]
        boots=sorted(math.exp(statistics.mean(rng.choices(logs,k=len(logs)))) for _ in range(5000))
        def p95(v):return sorted(v)[math.ceil(.95*len(v))-1]
        return {'wall_geo_ratio':math.exp(statistics.mean(logs)),'ratio_ci95':[boots[125],boots[4874]],
                'base_median_ms':statistics.median(b),'candidate_median_ms':statistics.median(c),'base_p95_ms':p95(b),'candidate_p95_ms':p95(c),
                'cpu_ratio':statistics.median(x['cpu_ms'] for x in raw[cand])/statistics.median(x['cpu_ms'] for x in raw[base]),
                'rss_ratio':statistics.median(x['peak_rss_kib'] for x in raw[cand])/statistics.median(x['peak_rss_kib'] for x in raw[base])}
    with tempfile.TemporaryDirectory(prefix='cbv-checked-tag-triad-',dir=a.out_dir) as td:
        output=Path(td)/'out.pgn'
        for ext,threads,mapped in cells:
            label=f'{a.tier} {ext} T={threads} '+('mmap' if mapped else 'pos')
            expected=manifest['export_sha256'][ext];raw={arm:[] for arm in arms}
            for i in range(-1,a.repetitions):
                order=perms[i%len(perms)];pair={}
                for arm in order:
                    try:pair[arm]=bench.run_measured(arms[arm],a.fixtures/f'{stem}.{ext}',output,threads,mapped)
                    except Exception as e:
                        summary['failure']={'label':label,'arm':arm,'pair':i,'error':str(e)};save();raise
                if any(x['games']!=games or x['failures']!=0 or x['sha256']!=expected for x in pair.values()):
                    summary['failure']={'label':label,'pair':i,'expected_sha256':expected,'observed':pair};save()
                    raise AssertionError('native parity drift; classify actual affected records before acceptance')
                if i>=0:
                    for arm,value in pair.items():raw[arm].append(value)
            row={'label':label,'games':games,'sha256':expected,'bytes':raw['checked'][0]['bytes'],'raw':raw,
                 'repin_vs_published':compare(raw,'published','repin'),
                 'checked_vs_published':compare(raw,'published','checked'),
                 'checked_vs_repin':compare(raw,'repin','checked')}
            summary['cells'].append(row);save()
            print(label,json.dumps({k:v for k,v in row.items() if k!='raw'}),flush=True)
    return 0

if __name__=='__main__':raise SystemExit(main())
