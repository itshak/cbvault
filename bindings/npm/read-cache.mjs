// Bounded, per-companion read-through cache, never a whole-file snapshot.
// Eight 64 KiB blocks per source (<=16 MiB across at most 32 companions).
const BLOCK=65536, BLOCK_BIG=BigInt(BLOCK), MAX_BLOCKS=8;
export function cachedRead(size, read){
  const blocks=new Map();
  return (offset,length)=>{
    if(length>BLOCK)return read(offset,length);
    if(length===0)return new Uint8Array(0);
    let result;
    let done=0;
    while(done<length){
      const at=offset+BigInt(done), start=(at/BLOCK_BIG)*BLOCK_BIG;
      const inner=Number(at-start);
      let bytes=blocks.get(start);
      if(bytes){blocks.delete(start);}else{
        const count=Number(size-start>BLOCK_BIG?BLOCK_BIG:size-start);
        bytes=read(start,count);
        if(bytes.length!==count)throw Object.assign(new Error("truncated"),{code:"truncated"});
      }
      blocks.set(start,bytes);
      if(blocks.size>MAX_BLOCKS)blocks.delete(blocks.keys().next().value);
      const n=Math.min(length-done,bytes.length-inner);
      if(n<=0)throw Object.assign(new Error("truncated"),{code:"truncated"});
      // Private callback view: Rust validates and copies synchronously before
      // the next host invocation. A cross-block read alone needs assembly.
      if(done===0&&n===length)return bytes.subarray(inner,inner+n);
      result??=new Uint8Array(length);
      result.set(bytes.subarray(inner,inner+n),done);
      done+=n;
    }
    return result;
  };
}
