// This module contains no database I/O. Open one dedicated worker per source
// session so cancellation and disposal release WASM memory and descriptors.
import {Worker} from "node:worker_threads";
import {exportPgn} from "./export.mjs";
const fail=code=>Object.assign(new Error(code),{code});
const validId=id=>Number.isInteger(id)&&id>0&&id<=0xffffffff;
const validPage=(offset,limit)=>typeof offset==="bigint"&&offset>=0n&&offset<=0xffffffffffffffffn&&Number.isInteger(limit)&&limit>=0&&limit<=1024;
export async function openFiles(primary,files,{signal,legacyEncoding="windows-1252"}={}){
  const codepage={"windows-1252":1252,"windows-1253":1253}[legacyEncoding];
  if(!codepage)throw fail("unsupported_encoding");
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
    queryFirstPage:(atoms,limit)=>validPage(0n,limit)?call("queryFirstPage",[atoms,limit]):Promise.reject(fail("invalid_argument")),
    queryNextPage:limit=>validPage(0n,limit)?call("queryNextPage",[limit]):Promise.reject(fail("invalid_argument")),
    getStartBoard96:id=>validId(id)?call("getStartBoard96",[id]):Promise.reject(fail("invalid_argument")),
    openingStatistics:(board,atoms=[])=>board instanceof Uint8Array&&board.length===96?call("openingStatistics",[board,atoms]):Promise.reject(fail("invalid_argument")),
    liveGameIds:(first,last)=>validId(first)&&validId(last)&&last>=first&&last-first<1024?call("liveGameIds",[first,last]):Promise.reject(fail("invalid_argument")),
    importBatch:(first,limit)=>validId(first)&&Number.isInteger(limit)&&limit>=1&&limit<=128?call("importBatch",[first,limit]):Promise.reject(fail("invalid_argument")),
    getRecordJson:id=>validId(id)?call("getRecordJson",[id]):Promise.reject(fail("invalid_argument")),
    getMoves:id=>validId(id)?call("getMoves",[id]):Promise.reject(fail("invalid_argument")),
    pageIds:(offset,limit)=>validPage(offset,limit)?call("pageIds",[offset,limit]):Promise.reject(fail("invalid_argument")),
    close:()=>close()
  };
  return {...api,exportPgn:(ids,options)=>exportPgn(batch=>call("getPgnBatch",[batch]),ids,options)};
}
