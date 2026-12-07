#!/usr/bin/env python3
"""Separate same-binary and source-identical rebuild controls; exact native fingerprints."""
import argparse,json,pathlib,random,statistics
from importlib.machinery import SourceFileLoader
p=argparse.ArgumentParser()
p.add_argument('--tier',required=True)
p.add_argument('--fixtures',type=pathlib.Path,required=True)
p.add_argument('--base',type=pathlib.Path,required=True)
p.add_argument('--head',type=pathlib.Path,required=True)
p.add_argument('--rebuilt',type=pathlib.Path,required=True)
p.add_argument('--report',type=pathlib.Path,required=True)
a=p.parse_args()
n=SourceFileLoader('native_bench',str(pathlib.Path(__file__).with_name('native-bench.py'))).load_module()
m=json.loads(n.MANIFEST.read_text())['tiers'][a.tier]
rng=random.Random(80917)
cells=[]
for ext in ('cbh','2cbh'):
 for probe in ('native_workload','random_move_decode_probe'):
  data={k:[] for k in ('A','A2','C','B')}
  for i in range(-1,40):
   order=list(data);rng.shuffle(order)
   for k in order:
    exe=({'B':a.head,'C':a.rebuilt}.get(k,a.base))/probe
    cmd=[exe,a.fixtures/(m['stem']+'.'+ext),m['games']]
    if probe=='native_workload':cmd+=['random-moves',1]
    r,_=n.checked_json(cmd)
    assert tuple(r[x] for x in ('count','units','fingerprint'))==tuple(m['workloads']['random-moves'][x] for x in ('count','units','fingerprint'))
    if i>=0:data[k].append(r)
  summary={}
  for k in data:
   ratios=[b['seconds']/a['seconds'] for a,b in zip(data['A'],data[k])]
   boot=sorted(statistics.median(rng.choices(ratios,k=len(ratios))) for _ in range(3000))
   summary[k]={'median_seconds':statistics.median(r['seconds'] for r in data[k]),'ratio':statistics.median(ratios),'ci95':[boot[75],boot[2925]]}
  cells.append({'format':ext,'probe':probe,'summary':summary,'samples':data})
  a.report.write_text(json.dumps(cells,indent=2)+'\n')
  print(ext,probe,summary,flush=True)
