import json,statistics,random, pathlib
from collections import defaultdict
def boot(rs):
 r=random.Random(12345);n=len(rs);v=sorted(statistics.median(r.choices(rs,k=n)) for i in range(4000))
 return [v[100],v[3899]]
for kind in ['adoption','scalar']:
 for p in sorted(pathlib.Path(kind+'-hosted').glob('*/report.json')):
    d=json.load(p.open());flags=[]
    for c in d['cells']:
      b=c['stats']['B'];a=c['stats']['A']
      if b['ci95'][0]>1:flags.append((c['format'],c['op'],c['threads'],round(100*(b['paired_ratio']-1),2)))
    print(kind,d['tier'],len(flags),'flags /',len(d['cells']),flags)
    for c in d['cells']:
      if c['op'] in ['metadata-date','metadata-score','logical-owned']:
        b=c['stats']['B'];print(' ',c['format'],c['op'],round(100*(b['paired_ratio']-1),2),[round(100*(x-1),2) for x in b['ci95']])
cells=defaultdict(lambda:defaultdict(dict))
for x in json.load(open('local/paired.json'))['rows']:cells[x['format'],x['operation']][x['round']][x['arm']]=x
print('LOCAL')
for k,v in cells.items():
 assert len({(x['count'],x['units'],x['fingerprint']) for z in v.values() for x in z.values()})==1,k
 print(k,[(a,round(100*(statistics.median(rs)-1),2),[round(100*(z-1),2) for z in boot(rs)]) for a in ['A2','B','C'] for rs in [[x[a]['seconds']/x['A']['seconds'] for x in v.values()]]])
