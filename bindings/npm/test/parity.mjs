import {openFiles} from "../node.mjs";
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";
const root=process.argv[2];
for(const [name,ext] of [["portable-classic","cbh"],["portable-v2","2cbh"]]){
  const dir=path.join(root,name);
  const files=fs.readdirSync(dir).map(n=>path.join(dir,n));
  const db=await openFiles(name+"."+ext,files);
  try{
    assert.equal(db.info().records,3);
    assert.equal(db.getPgn(1),fs.readFileSync(dir+".pgn","utf8"));
    assert.equal(db.getRecordJson(1),fs.readFileSync(dir+".json","utf8"));
    const mv=fs.readFileSync(dir+".moves");
    assert.deepEqual([...db.getMoves(1)],Array.from({length:mv.length/2},(_,i)=>mv.readUInt16LE(i*2)));
    const query=db.queryFirstPage([{kind:"elo",side:"white",min:2600}],1);
    assert.equal(query.total,BigInt(fs.readFileSync(dir+".count","utf8")));
    assert.deepEqual([...query.ids],[1]); assert.equal(query.hasMore,true);
    const next=db.queryNextPage(1); assert.deepEqual([...next.ids],[3]); assert.equal(next.hasMore,false);assert.equal(next.total,query.total);
    const board=db.getStartBoard96(1);
    assert.deepEqual([...board],[...fs.readFileSync(dir+".board96")]);
    const positional=db.queryFirstPage([{kind:"position",board96:[...board],all_variations:false}],10);
    assert.deepEqual([...positional.ids],[1,2,3]);
    assert.equal(positional.total,3n);
    const opening=db.openingStatistics(board);
    assert.equal(opening.total,3n);assert.equal(opening.rows.length,1);
    assert.equal(opening.rows[0].move,1804);assert.equal(opening.rows[0].count,3n);
    assert.deepEqual(JSON.parse(JSON.stringify(opening,(_,v)=>typeof v==="bigint"?String(v):v)),JSON.parse(fs.readFileSync(dir+".opening","utf8")));
    const page=db.pageIds(0n,10);
    assert.deepEqual([...page.ids],[1,2,3]);
    assert.equal(page.total,3n);
    const chunks=[];for await(const chunk of db.exportPgn([1,2,3])){assert(chunk.length<=65536);chunks.push(chunk);}
    assert.deepEqual(Buffer.concat(chunks),fs.readFileSync(dir+".bulk.pgn"));
    const cancel=new AbortController();const stream=db.exportPgn([1,2,3],{signal:cancel.signal});
    await stream.next();cancel.abort();await assert.rejects(()=>stream.next(),e=>e.code==="cancelled");
    assert.throws(()=>db.getPgn(0),e=>e.code==="invalid_argument");
  }finally{db.close();}
  console.log(name,"WASM native PGN/Move2/IDs exact parity");
}

// A same-path replacement must never silently return an old/new mix. All
// inputs below are generated copies, and the original fixtures remain intact.
const temp=fs.mkdtempSync(path.join(root,"stale-"));
try{
  const name="portable-classic", source=path.join(root,name);
  for(const n of fs.readdirSync(source))fs.copyFileSync(path.join(source,n),path.join(temp,n));
  const files=fs.readdirSync(temp).map(n=>path.join(temp,n));
  const primary=path.join(temp,name+".cbh");
  const db=await openFiles(name+".cbh",files);
  try{
    fs.copyFileSync(primary,primary+".replacement");
    fs.renameSync(primary+".replacement",primary);
    assert.throws(()=>db.getPgn(1),e=>e.code==="stale_source");
    assert.throws(()=>db.info(),e=>e.code==="closed");
  }finally{db.close();}
}finally{fs.rmSync(temp,{recursive:true,force:true});}
