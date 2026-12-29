// This source is copied into a clean outside consumer directory; it imports
// the actual installed local npm tarball, not the source workspace.
import {openFiles,openPath} from "cbvault/node";
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";
const fixtures=process.argv[2];
for(const [name,extension,legacyEncoding] of [
  ["consumer-classic","cbh","windows-1252"],
  ["consumer-v2","2cbh","windows-1252"],
  ["consumer-greek","cbh","windows-1253"]
]){
  const dir=path.join(fixtures,name),files=fs.readdirSync(dir).map(n=>path.join(dir,n));
  const db=name==="consumer-classic"?await openPath(path.join(dir,name+"."+extension),{legacyEncoding}):await openFiles(name+"."+extension,files,{legacyEncoding});
  try{
    assert.equal((await db.info()).legacyCodepage,legacyEncoding==="windows-1253"?1253:1252);
    const first=await db.importBatch(1,2);
    assert.equal(first.scanned,2);assert.equal(first.deleted,1);assert.equal(first.next,3);
    assert.deepEqual(first.games.map(g=>g.id),[1]);
    assert.equal(first.games[0].pgn,fs.readFileSync(dir+"-1.pgn","utf8"));
    assert(first.games[0].pgn.includes("Παππάς, Νίκος"));
    assert(first.games[0].pgn.includes("García, José"));
    assert(first.games[0].pgn.includes("A generated annotation."));
    const second=await db.importBatch(first.next,3);
    assert.equal(second.scanned,3);assert.equal(second.nonGame,1);assert.equal(second.invalid,1);assert.equal(second.next,null);
    assert.deepEqual(second.failures,[{id:5,code:"invalid_record"}]);
    assert.deepEqual(second.games.map(g=>g.id),[4]);
    assert.equal(second.games[0].pgn,fs.readFileSync(dir+"-4.pgn","utf8"));
    if(name==="consumer-greek"){
      assert(second.games[0].pgn.includes("Παππάς"));assert(second.games[0].pgn.includes("García"));
      assert(second.games[0].pgn.includes("{Παππάς}"));
      const record=JSON.parse(await db.getRecordJson(4));
      assert(record.record.game.line.initial_comments.includes("Παππάς"));
      const matches=await db.queryFirstPage([{kind:"text",field:"white",mode:"prefix",value:"Παππάς"}],10);
      assert.deepEqual([...matches.ids],[1,4]);
    }
    if(name==="consumer-classic")assert(second.games[0].pgn.includes("ÐáððÜò"),"ambiguous legacy bytes are never auto-guessed");
    console.log(JSON.stringify({name,firstUsefulGames:first.games.length,scanned:first.scanned+second.scanned,written:first.games.length+second.games.length,
      skippedDeleted:first.deleted+second.deleted,skippedNonGame:first.nonGame+second.nonGame,skippedInvalid:first.invalid+second.invalid,legacyEncoding}));
  }finally{await db.close();}
}
