// Build a clean consumer of the installed private tarball, including its
// generated Worker and WASM assets. No source-tree alias or CDN fallback.
import fs from "node:fs";
import path from "node:path";
import http from "node:http";
import assert from "node:assert/strict";
import {build} from "vite";
import {chromium,firefox,webkit} from "playwright";
const root=path.resolve(process.argv[2]),fixture=path.resolve(process.argv[3]);
const engine={chromium,firefox,webkit}[process.argv[4]];
assert(engine);
fs.writeFileSync(path.join(root,"index.html"),'<!doctype html><title>Installed CBVault</title><script type="module" src="/app.js"></script>');
fs.writeFileSync(path.join(root,"app.js"),`
import {openFiles} from "cbvault";
window.read=async (name,ext,sources)=>{
  const db=await openFiles(name+"."+ext,sources.map(([n,bytes])=>new File([new Uint8Array(bytes)],n)));
  try{
    const batch=await db.importBatch(1,3);
    const info=await db.info();
    return {pgn:batch.games[0].pgn,scanned:batch.scanned,info};
  }finally{db.close();}
};`);
await build({root,worker:{format:"es"},logLevel:"warn",build:{outDir:"dist",emptyOutDir:true}});
const dist=path.join(root,"dist");
const types={".js":"text/javascript",".wasm":"application/wasm",".html":"text/html"};
const server=http.createServer((req,res)=>{
  const file=path.resolve(dist,req.url==="/"? "index.html":"."+req.url);
  if(!file.startsWith(dist+path.sep)||!fs.existsSync(file)){res.writeHead(404).end();return;}
  res.setHeader("Content-Type",types[path.extname(file)]??"application/octet-stream");
  fs.createReadStream(file).pipe(res);
});
await new Promise(resolve=>server.listen(0,"127.0.0.1",resolve));
let browser;
try{
  browser=await engine.launch({headless:true});
  const page=await browser.newPage();
  const origin="http://127.0.0.1:"+server.address().port;
  const external=[];
  page.on("request",r=>{const url=new URL(r.url());if(url.origin!==origin||!["http:","blob:"].includes(url.protocol)||r.method()!=="GET")external.push(r.url());});
  await page.goto(origin);
  await page.waitForFunction(()=>typeof window.read==="function");
  for(const [name,ext] of [["portable-classic","cbh"],["portable-v2","2cbh"]]){
    const dir=path.join(fixture,name),sources=fs.readdirSync(dir).map(n=>[n,[...fs.readFileSync(path.join(dir,n))]]);
    const result=await page.evaluate(({name,ext,sources})=>window.read(name,ext,sources),{name,ext,sources});
    assert.equal(result.pgn,fs.readFileSync(dir+".pgn","utf8"));assert.equal(result.scanned,3);assert.equal(result.info.records,3);
  }
  assert.deepEqual(external,[]);
  console.log(process.argv[4],"installed tarball Vite Worker/WASM parity passed");
}finally{await browser?.close();server.close();}
