// Exercise deterministic source replacement *inside* a host read, before any
// bytes may escape the operation. This uses only generated fixture copies.
import {openFiles} from "../node-source.mjs";
import fs from "node:fs";
import path from "node:path";
import assert from "node:assert/strict";
const source=path.join(process.argv[2],"portable-classic");
const temp=fs.mkdtempSync(path.join(process.argv[2],"mid-read-"));
try{
  for(const name of fs.readdirSync(source))fs.copyFileSync(path.join(source,name),path.join(temp,name));
  const moves=path.join(temp,"portable-classic.cbg"),inode=fs.statSync(moves,{bigint:true}).ino;
  const files=fs.readdirSync(temp).map(n=>path.join(temp,n));
  const db=await openFiles("portable-classic.cbh",files);
  let changed=false;const original=fs.readSync;
  try{
    fs.readSync=function(fd,...args){
      const n=original.call(fs,fd,...args);
      if(!changed&&fs.fstatSync(fd,{bigint:true}).ino===inode){
        fs.copyFileSync(moves,moves+".replacement");
        fs.renameSync(moves+".replacement",moves);changed=true;
      }
      return n;
    };
    assert.throws(()=>db.getPgn(1),e=>e.code==="stale_source");
    assert(changed);assert.throws(()=>db.info(),e=>e.code==="closed");
  }finally{fs.readSync=original;db.close();}
}finally{fs.rmSync(temp,{recursive:true,force:true});}
console.log("mid-read replacement rejected before data escaped");
