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
    assert.equal(db.info().records,1);
    assert.equal(db.getPgn(1),fs.readFileSync(dir+".pgn","utf8"));
    const mv=fs.readFileSync(dir+".moves");
    assert.deepEqual([...db.getMoves(1)],Array.from({length:mv.length/2},(_,i)=>mv.readUInt16LE(i*2)));
    const page=db.pageIds(0n,10);
    assert.deepEqual([...page.ids],[1]);
    assert.equal(page.total,1n);
    assert.throws(()=>db.getPgn(0),e=>e.code==="invalid_argument");
  }finally{db.close();}
  console.log(name,"WASM native PGN/Move2/IDs exact parity");
}
