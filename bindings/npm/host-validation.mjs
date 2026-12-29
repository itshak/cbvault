// Boundary-only shape/size validation. ChessDB/Rust remains authoritative for
// query semantics, board legality, capability and cursor checks.
const fail=code=>Object.assign(new Error(code),{code});
export function codepageNumber(value){
  if(value==="windows-1252")return 1252;
  if(value==="windows-1253")return 1253;
  throw fail("unsupported_encoding");
}
export function queryJson(atoms){
  if(!Array.isArray(atoms)||atoms.length>16)throw fail("invalid_argument");
  for(const atom of atoms){
    if(!atom||typeof atom!=="object"||Array.isArray(atom))throw fail("invalid_argument");
    // The admitted wire vocabulary uses scalars plus exactly one Board96
    // vector. Reject nested/unknown/pathological input before serialization.
    let count=0;
    for(const key in atom){
      if(!Object.hasOwn(atom,key))continue;
      const value=atom[key];
      if(++count>6)throw fail("invalid_argument");
      if(key==="board96"){
        if(!Array.isArray(value)||value.length!==96||value.some(b=>!Number.isInteger(b)||b<0||b>255))throw fail("invalid_argument");
      }else if(value!==null&&value!==undefined&&!(typeof value==="string"&&value.length<=1024)&&
        !(typeof value==="number"&&Number.isFinite(value))&&typeof value!=="boolean")throw fail("invalid_argument");
    }
  }
  const json=JSON.stringify(atoms);
  if(new TextEncoder().encode(json).length>8192)throw fail("resource_limit");
  return json;
}
