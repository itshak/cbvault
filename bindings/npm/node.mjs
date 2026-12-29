import {codepageNumber,queryJson} from "./host-validation.mjs";
// This module contains no database I/O. Open one dedicated worker per source
// session so cancellation and disposal release WASM memory and descriptors.
import {Worker} from "node:worker_threads";
import {exportPgn} from "./export.mjs";
const fail=code=>Object.assign(new Error(code),{code});
const validId=id=>Number.isInteger(id)&&id>0&&id<=0xffffffff;
const validPage=(offset,limit)=>typeof offset==="bigint"&&offset>=0n&&offset<=0xffffffffffffffffn&&Number.isInteger(limit)&&limit>=0&&limit<=1024;
export async function openFiles(primary,files,{signal,legacyEncoding="windows-1252"}={}){
  const codepage=codepageNumber(legacyEncoding);
  if(!Array.isArray(files)||files.length>32)throw fail("invalid_argument");
  const worker=new Worker(new URL("./node-worker.mjs",import.meta.url),{trackUnmanagedFds:true});
  let pending,closed=false,next=1,closing;
  function close(code="closed"){
    if(closed)return closing;
    closed=true;
    signal?.removeEventListener("abort",abort);
    // In-flight native work is interrupted by terminating only its worker.
    if(pending){
      pending.reject(fail(code));pending=undefined;
      closing=worker.terminate().then(()=>undefined);
    }else{
      closing=new Promise(resolve=>{
        worker.once("exit",resolve);
        try{worker.postMessage({id:next++,method:"close",args:[]});}catch{worker.terminate();}
      }).then(()=>undefined);
    }
    return closing;
  }
  const abort=()=>close("cancelled");
  worker.on("error",()=>close("worker_error"));
  worker.on("exit",()=>{if(!closed){closed=true;signal?.removeEventListener("abort",abort);pending?.reject(fail("worker_exit"));pending=undefined;}});
  worker.on("message",data=>{
    if(closed)return;
    if(!pending||data.id!==pending.id){close("protocol_error");return;}
    const done=pending;pending=undefined;
    if(data.error){done.reject(fail(data.error.code));close();}else done.resolve(data.result);
  });
  function call(method,args=[]){
    if(closed)return Promise.reject(fail("closed"));
    if(pending)return Promise.reject(fail("busy"));
    return new Promise((resolve,reject)=>{
      const id=next++;pending={id,resolve,reject};
      try{worker.postMessage({id,method,args});}catch{close("worker_error");}
    });
  }
  signal?.addEventListener("abort",abort,{once:true});
  if(signal?.aborted){await close("cancelled");throw fail("cancelled");}
  try{await call("open",[primary,files,codepage]);}catch(error){await close();throw error;}
  const api={
    info:()=>call("info"),
    getPgn:(id,annotations=true)=>validId(id)&&typeof annotations==="boolean"?call("getPgn",[id,annotations]):Promise.reject(fail("invalid_argument")),
    queryFirstPage:async(atoms,limit)=>validPage(0n,limit)?call("queryFirstPage",[queryJson(atoms),limit]):Promise.reject(fail("invalid_argument")),
    queryNextPage:limit=>validPage(0n,limit)?call("queryNextPage",[limit]):Promise.reject(fail("invalid_argument")),
    getStartBoard96:id=>validId(id)?call("getStartBoard96",[id]):Promise.reject(fail("invalid_argument")),
    openingStatistics:async(board,atoms=[])=>board instanceof Uint8Array&&board.length===96?call("openingStatistics",[board,queryJson(atoms)]):Promise.reject(fail("invalid_argument")),
    liveGameIds:(first,last)=>validId(first)&&validId(last)&&last>=first&&last-first<1024?call("liveGameIds",[first,last]):Promise.reject(fail("invalid_argument")),
    importBatch:(first,limit)=>validId(first)&&Number.isInteger(limit)&&limit>=1&&limit<=128?call("importBatch",[first,limit]):Promise.reject(fail("invalid_argument")),
    getRecordJson:id=>validId(id)?call("getRecordJson",[id]):Promise.reject(fail("invalid_argument")),
    getMoves:id=>validId(id)?call("getMoves",[id]):Promise.reject(fail("invalid_argument")),
    pageIds:(offset,limit)=>validPage(offset,limit)?call("pageIds",[offset,limit]):Promise.reject(fail("invalid_argument")),
    close:()=>close()
  };
  return {...api,exportPgn:(ids,options)=>exportPgn(batch=>call("getPgnBatch",[batch]),ids,options)};
}

// Convenience discovery is restricted to the selected header's directory and
// generation. The Rust companion validator remains authoritative.
const classicExtensions=new Set("cbh cbg cba cbp cbt cbc cbs cbe cbj cbl cbtt cbm flags cit cib cit2 cib2 cbb cbgi".split(" "));
const modernExtensions=new Set("2cbh 2cbg 2cba 2lid 2lgd 2lcd".split(" "));
const asciiFold=text=>text.replace(/[A-Z]/g,c=>c.toLowerCase());
export async function openPath(primaryPath,options={}){
  const {opendir,stat}=await import("node:fs/promises");
  const path=(await import("node:path")).default;
  if(typeof primaryPath!=="string"||!primaryPath)throw fail("invalid_argument");
  const absolute=path.resolve(primaryPath),name=path.basename(absolute);
  const ext=asciiFold(path.extname(name).slice(1));
  const allowed=ext==="cbh"?classicExtensions:ext==="2cbh"?modernExtensions:null;
  if(!allowed)throw fail("invalid_argument");
  if(options.signal?.aborted)throw fail("cancelled");
  if(!(await stat(absolute)).isFile())throw fail("invalid_argument");
  const stem=asciiFold(name.slice(0,name.lastIndexOf(".")));
  const directory=await opendir(path.dirname(absolute));
  const selected=[];let visited=0;
  for await(const entry of directory){
    if(options.signal?.aborted)throw fail("cancelled");
    if(++visited>100000)throw fail("resource_limit");
    const dot=entry.name.lastIndexOf(".");
    if(dot<1||asciiFold(entry.name.slice(0,dot))!==stem||!allowed.has(asciiFold(entry.name.slice(dot+1))))continue;
    // An explicit manifest can intentionally supply a symlink; implicit
    // discovery does not follow a matching unrelated link out of the folder.
    if(!entry.isFile())throw fail("invalid_argument");
    selected.push(path.join(path.dirname(absolute),entry.name));
    if(selected.length>32)throw fail("resource_limit");
  }
  return openFiles(name,selected,options);
}
