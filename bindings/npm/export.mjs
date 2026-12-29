// Export only native writer bytes. No JS PGN syntax, parsing, rewriting,
// separators or alternate chess rules. Pull-based backpressure is explicit.
const fail=code=>Object.assign(new Error(code),{code});
const CHUNK=64*1024, MAX_RECORDS=1000000;
export async function* exportPgn(getPgn,ids,{signal,maxRecords=MAX_RECORDS}={}){
  if(!Number.isSafeInteger(maxRecords)||maxRecords<1||maxRecords>MAX_RECORDS)throw fail("invalid_argument");
  const encoder=new TextEncoder();
  let count=0;
  for await(const id of ids){
    if(signal?.aborted)throw fail("cancelled");
    if(++count>maxRecords)throw fail("resource_limit");
    const pgn=await getPgn(id,true);
    const bytes=encoder.encode(pgn);
    for(let at=0;at<bytes.length;at+=CHUNK){
      if(signal?.aborted)throw fail("cancelled");
      yield bytes.slice(at,at+CHUNK);
    }
  }
  if(signal?.aborted)throw fail("cancelled");
}
