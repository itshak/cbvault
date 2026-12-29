// Opt-in public-corpus qualification. All source files must have passed the
// repository's checksum-verified corpus extraction; never use private data.
import {openFiles} from "../node.mjs";
import fs from "node:fs";
import path from "node:path";
import {createHash} from "node:crypto";
import {performance} from "node:perf_hooks";
import assert from "node:assert/strict";
const [directory,stem,tier,selectedFamily]=process.argv.slice(2);
assert(!selectedFamily||["cbh","2cbh"].includes(selectedFamily));
const manifest=JSON.parse(fs.readFileSync(new URL("../../../scripts/bench-corpus/native-manifest.json",import.meta.url),"utf8")).tiers[tier];
assert.equal(stem,manifest.stem);
const ext={
  cbh:new Set("cbh cbg cba cbp cbt cbc cbs cbe cbj cbl cbtt cbm flags cit cib cit2 cib2 cbb cbgi".split(" ")),
  "2cbh":new Set("2cbh 2cbg 2cba 2lid 2lgd 2lcd".split(" "))
};
for(const family of selectedFamily?[selectedFamily]:["cbh","2cbh"]){
  const paths=fs.readdirSync(directory).filter(n=>n.startsWith(stem+".")&&ext[family].has(n.slice(stem.length+1))).map(n=>path.join(directory,n));
  let peakRss=process.memoryUsage().rss, peakHeap=0, peakExternal=0;
  function observe(){const m=process.memoryUsage();peakRss=Math.max(peakRss,m.rss);peakHeap=Math.max(peakHeap,m.heapUsed);peakExternal=Math.max(peakExternal,m.external);}
  const start=performance.now();const db=await openFiles(stem+"."+family,paths), openMs=performance.now()-start;
  try{
    const records=(await db.info()).records;
    assert.equal(records,manifest.slots[family]-(family==="2cbh"?1:0)); // 2CBH physical slot count includes its header.
    const firstStart=performance.now();
    const first=await db.queryFirstPage([],1000);
    const firstPageMs=performance.now()-firstStart;
    assert.equal(first.total,BigInt(manifest.games));
    const openingStart=performance.now();
    const opening=await db.openingStatistics(await db.getStartBoard96(first.ids[0]));
    const openingMs=performance.now()-openingStart;
    observe();
    const hash=createHash("sha256");
    let games=0,bytes=0,pageScans=0;
    async function* ids(){for(let begin=1;begin<=records;begin+=1024){const batch=await db.liveGameIds(begin,Math.min(records,begin+1023));pageScans++;for(const id of batch){games++;yield id;}}}
    const exportStart=performance.now();
    for await(const chunk of db.exportPgn(ids())){
      hash.update(chunk);bytes+=chunk.length;observe();
    }
    const exportMs=performance.now()-exportStart, sha256=hash.digest("hex");
    const linearMemoryBytes=(await db.info()).linearMemoryBytes;
    console.log(JSON.stringify({family,tier,games,bytes,sha256,expectedSha256:manifest.export_sha256[family],
      openMs,firstPageMs,openingMs,openingTotal:String(opening.total),exportMs,pageScans,
      linearMemoryBytes,peakRss,mainThreadPeakHeap:peakHeap,mainThreadPeakExternal:peakExternal,processMaxRssKiB:process.resourceUsage().maxRSS,node:process.version}));
    assert.equal(games,manifest.games);
    assert.equal(sha256,manifest.export_sha256[family]);
  }finally{await db.close();}
}
