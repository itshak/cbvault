#!/usr/bin/env python3
"""Independent position/edge oracle for the generated standard-start V4 PGN.

Requires python-chess. Only the synthetic, comment-free mainline corpus is
accepted; this is not a general PGN import parser. Uses all pawnless D4
symmetries for comparison independently of cbvault's preferred orientation.
No proprietary data is embedded or uploaded.
"""
import chess,collections,struct,re,pathlib,argparse
parser=argparse.ArgumentParser()
parser.add_argument("pgn",type=pathlib.Path)
parser.add_argument("ctg",type=pathlib.Path)
parser.add_argument("output",type=pathlib.Path)
args=parser.parse_args()
table={}
for l in pathlib.Path('crates/cbvault-format/src/ctg/moves.rs').read_text().splitlines():
 m=re.search(r'Some\(MoveCode \{ kind: Kind::(\w+), ordinal: (\d+), dfile: (\d+), drank: (\d+) \}\), // 0x([0-9a-f]+)',l)
 if m: table[int(m[5],16)]=(m[1].lower(),*map(int,m.group(2,3,4)))
print('known table',len(table),flush=True)
def sig(b):
 flip=not b.turn
 mirror=not b.castling_rights and chess.square_file(b.king(b.turn))<4
 bb=(b.pawns,b.knights,b.bishops,b.rooks,b.queens,b.kings,b.occupied_co[b.turn],b.castling_rights)
 if flip: bb=tuple(map(chess.flip_vertical,bb))
 if mirror: bb=tuple(map(chess.flip_horizontal,bb))
 ep=b.ep_square
 if ep is not None:
  f=chess.square_file(ep)
  if not any(b.piece_at(chess.square(x,4 if b.turn else 3))==chess.Piece(chess.PAWN,b.turn) for x in (f-1,f+1) if 0<=x<8): ep=None
  else: ep=f^(7 if mirror else 0)
 if not b.pawns and not b.castling_rights:
  bb=min(tuple(fn(v) for v in bb) for fn in (
   lambda v:v, chess.flip_horizontal, chess.flip_vertical, chess.flip_diagonal,
   lambda v:chess.flip_horizontal(chess.flip_vertical(v)),
   lambda v:chess.flip_vertical(chess.flip_diagonal(v)),
   lambda v:chess.flip_horizontal(chess.flip_diagonal(v)),
   lambda v:chess.flip_horizontal(chess.flip_vertical(chess.flip_diagonal(v)))))
 return (*bb,ep)
def code(b,m):
 p=b.piece_at(m.from_square)
 f=not b.turn; mirror=False
 def sq(s):
  return (chess.square_file(s) ^ (7 if mirror else 0), chess.square_rank(s) ^ (7 if f else 0))
 a,z=sq(m.from_square),sq(m.to_square)
 return (chess.piece_name(p.piece_type),sorted(sq(x) for x in b.pieces(p.piece_type,b.turn)).index(a),(z[0]-a[0])%8,(z[1]-a[1])%8)
def decode(k):
 bits=''.join(f'{x:08b}' for x in k[1:]); i=0
 b=chess.Board(None)
 codes={'0':None,'110':'P','111':'p','10010':'N','10011':'n','10100':'B','10101':'b','10110':'R','10111':'r','100000':'K','100001':'k','100010':'Q','100011':'q'}
 for f in range(8):
  for r in range(8):
   j=i+1
   while bits[i:j] not in codes:
    j+=1
    assert j<=len(bits)
   p=codes[bits[i:j]]
   if p: b.set_piece_at(chess.square(f,r),chess.Piece.from_symbol(p))
   i=j
 end=len(bits)
 if k[0]&64:
  for bit,rsq in zip(bits[-4:],[chess.H8,chess.A8,chess.H1,chess.A1]):
   if bit=='1': b.castling_rights|=chess.BB_SQUARES[rsq]
  end-=4
 if k[0]&32: b.ep_square=chess.square(int(bits[end-3:end],2),5)
 return b
records={}; offsets={}; source_rows={}; stats={}
blob=args.ctg.read_bytes()
for pos in range(4096,len(blob),4096):
 page=blob[pos:pos+4096]; n,used=struct.unpack('>HH',page[:4]); i=4
 for _ in range(n):
  k=page[i]&31; m=page[i+k]; b=decode(page[i:i+k]); s=sig(b)
  assert s not in records,(s,pos)
  records[s]=(b,list(page[i+k+1:i+k+m:2]),int.from_bytes(page[i+k+m:i+k+m+3],'big'))
  offsets[s]=pos+i
  block=page[i+k+m:i+k+m+33]
  stats[s]=tuple(int.from_bytes(block[j:j+3],"big") for j in (0,3,6,9))+(int.from_bytes(block[12:16],"big"),)
  i+=k+m+33
 assert i==used
print('decoded',len(records),'invalid python-chess',sum(not b.is_valid() for b,_,_ in records.values()),flush=True)
edges=collections.defaultdict(collections.Counter); visits=collections.Counter(); depths=collections.Counter(); final_cells=collections.Counter(); wdl=collections.defaultdict(collections.Counter)
# Parse only unique textual mainline prefixes in trie, avoiding replay of repeated games.
pgn=args.pgn.read_text()
games=re.split(r'(?=^\[Event )',pgn,flags=re.M)
trie={}
for g in games:
 if not g.strip(): continue
 text=g.split('\n\n',1)[1]
 assert not any(c in text for c in "(){};$"), "only generated mainline PGN supported"
 tokens=[t for t in text.split() if not re.fullmatch(r'\d+\.{1,3}|1-0|0-1|1/2-1/2|\*',t)]
 node=trie
 for t in tokens: node=node.setdefault(t,{})
 result=re.search(r'^\[Result "(1-0|0-1|1/2-1/2|\*)"\]',g,re.M)
 assert result
 node.setdefault('',collections.Counter())[result[1]]+=1
def walk(b,node,depth):
 s=sig(b); source_rows[b.fen(en_passant='fen')]=s; results=node.get('',collections.Counter()).copy()
 for san,child in node.items():
  if not san: continue
  m=b.parse_san(san)
  b.push(m)
  child_s=sig(b)
  child_results=walk(b,child,depth+1); b.pop()
  results.update(child_results)
  n=sum(child_results.values())
  if s in records:
   edges[s][(child_s,m.promotion or 0)]+=n
   if child_s in records: depths[depth]+=n
 if s in records:
  visits[s]+=sum(results.values())
  wdl[s].update({"wins":results["1-0" if b.turn else "0-1"],"losses":results["0-1" if b.turn else "1-0"],"draws":results["1/2-1/2"]})
  if node.get(''): final_cells[depth]+=sum(node[''].values())
 return results
n=sum(walk(chess.Board(),trie,0).values())
print('source games',n,'covered source positions',len(visits),'book only',len(records)-len(visits),'last covered edge depth',max(depths),'final source games covered',sum(final_cells.values()),flush=True)


assert len(visits)==len(records)
assert all(b.is_valid() for b,_,_ in records.values())
assert sum(final_cells.values())==n
assert all(visits[s]==n for s,(_,_,n) in records.items())
mismatches=[]
for s,actual in stats.items():
 expected=(visits[s],wdl[s]["wins"],wdl[s]["losses"],wdl[s]["draws"],10*wdl[s]["wins"]+5*wdl[s]["draws"])
 if actual!=expected: mismatches.append((records[s][0].fen(),actual,expected))
print("WDL/raw score discrepancies",len(mismatches),mismatches[:5])
assert not mismatches
print('source FEN rows',len(source_rows))
expected={}
for s,(b,bs,n) in records.items():
 if not bs:
  expected[s]=[]
  continue
 children=collections.defaultdict(set)
 for m in b.legal_moves:
  c=code(b,m)
  if m.promotion not in (None,chess.QUEEN):continue
  b.push(m); child=sig(b); b.pop()
  if child in records: children[c].add(offsets[child])
 expected[s]=[]
 for byte in bs:
  if byte==0x1f:
   expected[s].append((byte,None))
   continue
  hits=children[table[byte]]
  assert len(hits)==1,(byte,b.fen(),hits)
  assert hits <= {offsets[c] for c,_ in edges[s] if c in offsets}, (byte,b.fen(),hits)
  expected[s].append((byte,next(iter(hits))))
with args.output.open('w') as f:
 for fen,s in sorted(source_rows.items()):
  assert s in records,fen
  fixed={offset for _,offset in expected[s] if offset is not None}
  remaining={offsets[c] for c,_ in edges[s] if c in offsets}-fixed if any(byte==0x1f for byte,_ in expected[s]) else set()
  fields=[fen,str(offsets[s]),str(records[s][2]),','.join(f'{byte:02x}:{offset if offset is not None else "-"}' for byte,offset in expected[s]),','.join(map(str,sorted(remaining)))]
  print(*fields,sep='	',file=f)
print('wrote',args.output)
