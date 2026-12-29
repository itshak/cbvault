// Export only checked native writer bytes. Pull-based backpressure; a
// bounded 128-ID batch reduces Worker RPC overhead without buffering all IDs.
const fail=code=>Object.assign(new Error(code),{code});
const CHUNK=64*1024, MAX_RECORDS=1000000, BATCH=128;
async function* emit(getPgnBatch,ids,signal){
  let cursor=0;
  while(cursor<ids.length){
    if(signal?.aborted)throw fail("cancelled");
    const {bytes,consumed}=await getPgnBatch(Uint32Array.from(ids.slice(cursor)));
    if(!(bytes instanceof Uint8Array)||!Number.isInteger(consumed)||consumed<1||consumed>ids.length-cursor)throw fail("protocol_error");
    cursor+=consumed;
    for(let at=0;at<bytes.length;at+=CHUNK){
      if(signal?.aborted)throw fail("cancelled");
      yield bytes.slice(at,at+CHUNK);
    }
  }
}
export async function* exportPgn(getPgnBatch,ids,{signal,maxRecords=MAX_RECORDS}={}){
  if(!Number.isSafeInteger(maxRecords)||maxRecords<1||maxRecords>MAX_RECORDS)throw fail("invalid_argument");
  let count=0,batch=[];
  for await(const id of ids){
    if(signal?.aborted)throw fail("cancelled");
    if(!Number.isInteger(id)||id<1||id>0xffffffff)throw fail("invalid_argument");
    if(++count>maxRecords)throw fail("resource_limit");
    batch.push(id);
    if(batch.length===BATCH){yield* emit(getPgnBatch,batch,signal);batch=[];}
  }
  if(batch.length)yield* emit(getPgnBatch,batch,signal);
  if(signal?.aborted)throw fail("cancelled");
}
