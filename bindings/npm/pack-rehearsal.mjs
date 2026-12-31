// Non-publishing, exact distribution archive. The source manifest stays
// private. This script cannot publish, contact a registry or use credentials.
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import {fileURLToPath} from "node:url";
import {createHash} from "node:crypto";
import {execFileSync} from "node:child_process";
import assert from "node:assert/strict";
const source=path.dirname(fileURLToPath(import.meta.url));
const destination=path.resolve(process.argv[2]??".");
const manifest=JSON.parse(fs.readFileSync(path.join(source,"package.json"),"utf8"));
assert.equal(manifest.name,"cbvault");assert.equal(manifest.version,"0.10.1");assert.equal(manifest.private,true);
assert(!manifest.scripts&&!manifest.dependencies&&!manifest.optionalDependencies);
const digest=file=>createHash("sha256").update(fs.readFileSync(file)).digest("hex");
const licenseRoot=path.join(source,"generated/licenses");
// Fail closed if the standalone package or generated WASM notice differs
// from the canonical repository bytes, including the exact upstream MIT text.
const canonicalRoot=path.resolve(source,"../..");
for(const notice of ["LICENSE","LICENSE.oschess-cb-bridge","LICENSE.cbh2pgn","THIRD_PARTY_NOTICES.md"]){
  for(const relative of [notice,`generated/${notice}`]){
    assert.equal(digest(path.join(source,relative)),digest(path.join(canonicalRoot,notice)),relative);
  }
}
const inventory=JSON.parse(fs.readFileSync(path.join(licenseRoot,"manifest.json"),"utf8"));
const expectedDirectories=inventory.map(i=>i.name+"-"+i.version);
assert.equal(new Set(expectedDirectories).size,expectedDirectories.length);
assert.deepEqual(fs.readdirSync(licenseRoot).sort(),["manifest.json",...expectedDirectories].sort());
for(const entry of inventory){
  const dir=path.join(licenseRoot,entry.name+"-"+entry.version);
  assert(!fs.lstatSync(dir).isSymbolicLink());
  assert.deepEqual(fs.readdirSync(dir).sort(),entry.files.map(f=>f.name).sort());
  for(const f of entry.files){
    assert.equal(path.basename(f.name),f.name);
    const file=path.join(dir,f.name);assert(fs.lstatSync(file).isFile());
    assert.equal(digest(file),f.sha256);
  }
}
const stage=fs.mkdtempSync(path.join(os.tmpdir(),"cbvault-pack-rehearsal-"));
function copy(relative){
  const from=path.join(source,relative),to=path.join(stage,relative);
  assert(!fs.lstatSync(from).isSymbolicLink());
  if(fs.statSync(from).isDirectory()){
    fs.mkdirSync(to,{recursive:true});
    for(const name of fs.readdirSync(from))copy(path.join(relative,name));
  }else{
    assert(fs.statSync(from).isFile());fs.mkdirSync(path.dirname(to),{recursive:true});fs.copyFileSync(from,to);
  }
}
try{
  for(const file of new Set([...manifest.files,"LICENSE","README.md"]))copy(file);
  // Dev tooling is absent from the distributable runtime. The source manifest
  // remains private; this exact staged archive is installed by every consumer.
  delete manifest.private;delete manifest.devDependencies;
  fs.writeFileSync(path.join(stage,"package.json"),JSON.stringify(manifest,null,2)+"\n");
  fs.mkdirSync(destination,{recursive:true});
  const packed=JSON.parse(execFileSync("npm",["pack","--offline","--ignore-scripts","--json","--pack-destination",destination],{cwd:stage,encoding:"utf8"}))[0];
  assert.equal(packed.filename,`cbvault-${manifest.version}.tgz`);
  function allFiles(dir,relative=""){
    return fs.readdirSync(dir,{withFileTypes:true}).flatMap(entry=>{
      const child=path.posix.join(relative,entry.name);
      return entry.isDirectory()?allFiles(path.join(dir,entry.name),child):[child];
    });
  }
  assert.deepEqual(packed.files.map(f=>f.path).sort(),allFiles(stage).sort());
  assert(packed.files.every(({path:p})=>!p.includes("node_modules")&&!p.includes("test/")&&!p.includes(".map")&&!p.includes(".env")));
  for(const p of ["LICENSE","README.md","package.json","generated/cbvault_wasm_bg.wasm","generated/THIRD_PARTY_NOTICES.md","generated/LICENSE.oschess-cb-bridge","generated/LICENSE.cbh2pgn","LICENSE.oschess-cb-bridge","LICENSE.cbh2pgn","THIRD_PARTY_NOTICES.md","browser.d.mts","node.d.mts"])assert(packed.files.some(f=>f.path===p),p);
  const sha256=createHash("sha256").update(fs.readFileSync(path.join(destination,packed.filename))).digest("hex");
  fs.writeFileSync(path.join(destination,"pack.json"),JSON.stringify({...packed,sha256,revision:process.env.GITHUB_SHA??execFileSync("git",["rev-parse","HEAD"],{cwd:source,encoding:"utf8"}).trim(),publication:false},null,2)+"\n");
  console.log(packed.filename,sha256);
}finally{fs.rmSync(stage,{recursive:true,force:true});}
