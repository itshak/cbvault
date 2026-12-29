// Worker-owned read-only descriptors and independent WASM instance.
import {parentPort} from "node:worker_threads";
import {openFiles} from "./node-source.mjs";
let db;
parentPort.on("message",async ({id,method,args})=>{
  try{
    let result;
    if(method==="open"){
      if(db)throw Object.assign(new Error("already_open"),{code:"already_open"});
      db=await openFiles(...args);
    }else if(method==="close"){
      db?.close();db=undefined;
      parentPort.postMessage({id});parentPort.close();return;
    }else{
      if(!db)throw Object.assign(new Error("closed"),{code:"closed"});
      if(!["info","getPgn","getMoves","getRecordJson","getStartBoard96","pageIds","queryFirstPage","queryNextPage","openingStatistics","liveGameIds","getPgnBatch","importBatch"].includes(method))
        throw Object.assign(new Error("unsupported"),{code:"unsupported"});
      const operation=method==="queryFirstPage"?"queryFirstPageJson":method==="openingStatistics"?"openingStatisticsJson":method;
      result=db[operation](...args);
    }
    const transfer=(result instanceof Uint16Array||result instanceof Uint8Array||result instanceof Uint32Array)?[result.buffer]:result?.ids instanceof Uint32Array?[result.ids.buffer]:result?.bytes instanceof Uint8Array?[result.bytes.buffer]:[];
    parentPort.postMessage({id,result},transfer);
  }catch(error){
    const trap=error instanceof WebAssembly.RuntimeError;
    if(!trap){try{db?.close();}catch{}}db=undefined;
    // Do not expose platform path, local filename or provider error text.
    parentPort.postMessage({id,error:{code:trap?"engine_trap":error.code??"internal_error"}});
    parentPort.close();
  }
});
