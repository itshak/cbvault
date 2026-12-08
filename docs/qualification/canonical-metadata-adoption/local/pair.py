import subprocess,json,random,statistics,hashlib,os
from pathlib import Path
r=random.Random(4824)
base=Path('/tmp/cbvault-brett-native.AS1N16/native')
files={str(p):hashlib.file_digest(p.open('rb'),'sha256').hexdigest() for p in sorted(base.glob('realistic-25000.*')) if p.is_file()}
rows=[]
def run(a,f,op):
    exe=('A' if a=='A2' else a)+('-native' if op.startswith('random-') else '')
    args=['taskset','-c','3','./'+exe,str(base/('realistic-25000.'+f)),'25000',op]
    if op.startswith('random-'):args+=['1']
    out=subprocess.check_output(args,text=True)
    return json.loads(out.strip().splitlines()[-1])
for f in ['cbh','2cbh']:
 for op in ['metadata-date','metadata-score','logical-owned','random-moves','random-pgn']:
    for a in ['A','B','C']:run(a,f,op)
    for k in range(20):
        order=['A','A2','B','C'];r.shuffle(order)
        for a in order:
            rows.append(dict(format=f,operation=op,round=k,arm=a,**run(a,f,op)))
        Path('paired.json').write_text(json.dumps({'files':files,'rows':rows},indent=2))
    cell=[x for x in rows if x['format']==f and x['operation']==op]
    print(f,op, len(cell),flush=True)
assert all(hashlib.file_digest(Path(p).open('rb'),'sha256').hexdigest()==h for p,h in files.items())
