import {codepageNumber,queryJson} from "./host-validation.mjs";
import {exportPgn} from "./export.mjs";
// A single dedicated Worker per open set. One outstanding RPC enforces
// backpressure. Aborting terminates only this database session.
const fail=(code)=>Object.assign(new Error(code),{code});
const validId=id=>Number.isInteger(id)&&id>0&&id<=0xffffffff;
const validPage=(offset,limit)=>typeof offset==="bigint"&&offset>=0n&&offset<=0xffffffffffffffffn&&Number.isInteger(limit)&&limit>=0&&limit<=1024;
export async function openFiles(primary,files,{signal,legacyEncoding="windows-1252"}={}){
  const codepage=codepageNumber(legacyEncoding);
  if(typeof Worker!=="function")throw fail("unsupported_host");
  const selected=[];for(const file of files){if(selected.length===32)throw fail("resource_limit");selected.push(file);}
  const worker=new Worker(new URL("./worker.mjs",import.meta.url),{type:"module"});
  let pending, closed=false, next=1;
  function close(code="closed"){
    if(closed)return;
    closed=true;
    worker.terminate();
    signal?.removeEventListener("abort",abort);
    pending?.reject(fail(code));pending=undefined;
  }
  const abort=()=>close("cancelled");
  worker.onerror=()=>close("worker_error");
  worker.onmessage=({data})=>{
    if(!pending||data.id!==pending.id){close("protocol_error");return;}
    const done=pending;pending=undefined;
    if(data.error){done.reject(fail(data.error.code));close();}else{done.resolve(data.result);}
  };
  function call(method,args=[]){
    if(closed)return Promise.reject(fail("closed"));
    if(pending)return Promise.reject(fail("busy"));
    return new Promise((resolve,reject)=>{
      const id=next++;pending={id,resolve,reject};
      try{worker.postMessage({id,method,args});}catch{close("worker_error");}
    });
  }
  signal?.addEventListener("abort",abort,{once:true});
  if(signal?.aborted){close("cancelled");throw fail("cancelled");}
  try{await call("open",[primary,selected,codepage]);}
  catch(error){close();throw error;}
  const api = {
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
