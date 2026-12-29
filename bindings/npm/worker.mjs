// Dedicated Worker only. Uses synchronous slices from already selected File
// snapshots; database bytes never leave the local browser.
import init, { Session } from "./generated/cbvault_wasm.js";
import { cachedRead } from "./read-cache.mjs";
let session;
const ready = init();
let queue = Promise.resolve();
function fail(code) { return Object.assign(new Error(code), {code}); }
async function handle({id, method, args}) {
  try {
    await ready;
    let result;
    switch(method) {
      case "open": {
        if (session) throw fail("already_open");
        if (typeof FileReaderSync !== "function") throw fail("unsupported_host");
        const [primary, files, codepage] = args;
        if (!Array.isArray(files) || files.length > 32) throw fail("invalid_argument");
        const reader = new FileReaderSync();
        const sources = files.map(file=>{
          if (!(file instanceof File) || !Number.isSafeInteger(file.size)) throw fail("invalid_argument");
          return [file.name, BigInt(file.size), cachedRead(BigInt(file.size), (offset,length)=>{
            if (length > 1048576 || offset < 0n || offset + BigInt(length)>BigInt(file.size)) throw fail("resource_limit");
            const start=Number(offset);
            const bytes=new Uint8Array(reader.readAsArrayBuffer(file.slice(start,start+length)));
            if(bytes.length!==length) throw fail("truncated");
            return bytes;
          })];
        });
        session=new Session(primary,sources,codepage);
        break;
      }
      case "close": session?.free(); session=undefined; break;
      case "info": if(!session)throw fail("closed"); result=session.info(); break;
      case "getPgn": if(!session)throw fail("closed"); result=session.getPgn(...args); break;
      case "queryFirstPage": if(!session)throw fail("closed"); result=session.queryFirstPage(...args); break;
      case "queryNextPage": if(!session)throw fail("closed"); result=session.queryNextPage(...args); break;
      case "getStartBoard96": if(!session)throw fail("closed"); result=session.getStartBoard96(...args); break;
      case "openingStatistics": if(!session)throw fail("closed"); result=session.openingStatistics(...args); break;
      case "liveGameIds": if(!session)throw fail("closed"); result=session.liveGameIds(...args); break;
      case "getPgnBatch": if(!session)throw fail("closed"); result=session.getPgnBatch(...args); break;
      case "importBatch": if(!session)throw fail("closed"); result=session.importBatch(...args); break;
      case "getRecordJson": if(!session)throw fail("closed"); result=session.getRecordJson(...args); break;
      case "getMoves": if(!session)throw fail("closed"); result=session.getMoves(...args); break;
      case "pageIds": if(!session)throw fail("closed"); result=session.pageIds(...args); break;
      default: throw fail("unsupported");
    }
    const transfers=(result instanceof Uint16Array||result instanceof Uint8Array||result instanceof Uint32Array) ? [result.buffer] : result?.ids instanceof Uint32Array ? [result.ids.buffer] : result?.bytes instanceof Uint8Array ? [result.bytes.buffer] : [];
    self.postMessage({id,result},transfers);
  } catch (error) {
    const trap=error instanceof WebAssembly.RuntimeError;
    if(!trap){try{session?.free();}catch{}}session=undefined;
    self.postMessage({id,error:{code:trap?"engine_trap":error.code??"internal_error"}});
  }
}
self.onmessage=event=>{queue=queue.then(()=>handle(event.data));};
