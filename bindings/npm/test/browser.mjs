import fs from "node:fs";
import path from "node:path";
import http from "node:http";
import { chromium, firefox, webkit } from "playwright";
import assert from "node:assert/strict";
const fixtureRoot = path.resolve(process.argv[2]);
const engine = {chromium,firefox,webkit}[process.argv[3]];
assert(engine, "specify browser engine");
const packageRoot=path.resolve(new URL("..",import.meta.url).pathname);
const mime={".mjs":"text/javascript",".js":"text/javascript",".wasm":"application/wasm",".html":"text/html"};
// Test-only local server serves generated JS/WASM and one blank harness,
// never user database files. Generated fixture bytes are injected in the test.
const server=http.createServer((req,res)=>{
  if(req.url==="/"){res.setHeader("Content-Type","text/html");res.end("<!doctype html><title>CBVault binding test</title>");return;}
  const file=path.resolve(packageRoot,"."+req.url);
  if(!file.startsWith(packageRoot+path.sep)||!fs.existsSync(file)){res.writeHead(404).end();return;}
  res.setHeader("Content-Type",mime[path.extname(file)]??"application/octet-stream");
  fs.createReadStream(file).pipe(res);
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
let browser;
try{
  browser=await engine.launch({headless:true});
  const page=await browser.newPage();
  const unexpected=[];
  const origin="http://127.0.0.1:"+server.address().port;
  page.on("request",r=>{
    const url=new URL(r.url());
    // WebKit reports FileReaderSync local Blob reads as blob: URL requests.
    // Allow only same-origin local reads; no external origin or POST upload.
    if(url.origin!==origin||!["http:","blob:"].includes(url.protocol)||r.method()!=="GET")unexpected.push(r.url());
  });
  await page.goto(origin);
  for(const [name,ext] of [["portable-classic","cbh"],["portable-v2","2cbh"]]){
    const dir=path.join(fixtureRoot,name);
    const sources=fs.readdirSync(dir).map(n=>[n,[...fs.readFileSync(path.join(dir,n))]]);
    const out=await page.evaluate(async ({name,ext,sources})=>{
      const {openFiles}=await import("/browser.mjs");
      const files=sources.map(([n,bytes])=>new File([new Uint8Array(bytes)],n));
      const controller=new AbortController();
      const db=await openFiles(name+"."+ext,files,{signal:controller.signal});
      try{
        const info=await db.info();
        const pgn=await db.getPgn(1);
        const logical=await db.getRecordJson(1);
        const moves=Array.from(await db.getMoves(1));
        const query=await db.queryFirstPage([{kind:"elo",side:"white",min:2600}],1);
        const queryTotal=String(query.total);
        const queryIds=Array.from(query.ids);
        const next=await db.queryNextPage(1);
        const nextIds=Array.from(next.ids);
        const board=Array.from(await db.getStartBoard96(1));
        const positional=await db.queryFirstPage([{kind:"position",board96:board,all_variations:false}],10);
        const positionIds=Array.from(positional.ids);
        const opening=await db.openingStatistics(new Uint8Array(board));
        const openingTotal=String(opening.total),openingMove=opening.rows[0].move;
        const openingJson=JSON.stringify(opening,(_,v)=>typeof v==="bigint"?String(v):v);
        const live=Array.from(await db.liveGameIds(2,3));
        const page=await db.pageIds(0n,10);
        const total=String(page.total),ids=Array.from(page.ids);
        const bulk=[];for await(const chunk of db.exportPgn([1,2,3]))bulk.push(...chunk);
        const inFlight=db.info();
        const busy=await db.info().then(()=>false,e=>e.code==="busy");
        await inFlight;
        controller.abort();
        const closed=await db.info().then(()=>false,e=>e.code==="closed");
        return {info,pgn,logical,moves,total,ids,busy,closed,queryTotal,queryIds,nextIds,board,positionIds,bulk,openingTotal,openingMove,openingJson,live};
      }finally{db.close();}
    },{name,ext,sources});
    assert.equal(out.info.records,3);assert(out.info.linearMemoryBytes<=268435456);
    assert.equal(out.pgn,fs.readFileSync(dir+".pgn","utf8"));
    assert.equal(out.logical,fs.readFileSync(dir+".json","utf8"));
    const mv=fs.readFileSync(dir+".moves");
    assert.deepEqual(out.moves,Array.from({length:mv.length/2},(_,i)=>mv.readUInt16LE(i*2)));
    assert.deepEqual(out.ids,[1,2,3]);
    assert.equal(out.total,"3");
    assert.deepEqual(out.board,[...fs.readFileSync(dir+".board96")]);
    assert.deepEqual(out.positionIds,[1,2,3]);
    assert.deepEqual(out.live,[2,3]);
    assert.equal(out.openingTotal,"3");assert.equal(out.openingMove,1804);
    assert.deepEqual(JSON.parse(out.openingJson),JSON.parse(fs.readFileSync(dir+".opening","utf8")));
    assert.deepEqual(out.bulk,[...fs.readFileSync(dir+".bulk.pgn")]);
    assert.deepEqual(out.queryIds,[1]);assert.deepEqual(out.nextIds,[3]);
    assert.equal(out.queryTotal,fs.readFileSync(dir+".count","utf8"));
    assert.equal(out.busy,true);assert.equal(out.closed,true);
    console.log(process.argv[3],name,"WASM native PGN/Move2/IDs exact parity");
  }
  assert.deepEqual(unexpected,[]);
}finally{await browser?.close();server.close();}
