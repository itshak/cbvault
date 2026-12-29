import {exportPgn} from "./export.mjs";
// Node owns read-only descriptors. Each read checks the file identity and
// generation metadata before and after I/O; no implicit whole-file fallback.
import fs from "node:fs";
import path from "node:path";
import init, { Session } from "./generated/cbvault_wasm.js";
import { cachedRead } from "./read-cache.mjs";

let initialized;
function ready() {
  // Only reads the bundled WASM module, never a selected database.
  return initialized ??= init({module_or_path: fs.readFileSync(new URL("./generated/cbvault_wasm_bg.wasm", import.meta.url))});
}
const fail = (code) => Object.assign(new Error(code), {code});
const requireId=id=>{if(!Number.isInteger(id)||id<=0||id>0xffffffff)throw fail("invalid_argument");};
const requirePage=(offset,limit)=>{if(typeof offset!=="bigint"||offset<0n||offset>0xffffffffffffffffn||!Number.isInteger(limit)||limit<0||limit>1024)throw fail("invalid_argument");};
function same(a, b) {
  return a.dev === b.dev && a.ino === b.ino && a.size === b.size &&
    a.mtimeNs === b.mtimeNs && a.ctimeNs === b.ctimeNs;
}

export async function openFiles(primary, files,codepage=1252) {
  if (!Array.isArray(files) || files.length > 32) throw fail("invalid_argument");
  await ready();
  files = files.map(file=>path.resolve(file));
  const entries = [];
  let session;
  let closed = false;
  const close = () => {
    if (closed) return;
    closed = true;
    try {session?.free();} finally {for (const entry of entries) fs.closeSync(entry.fd);}
  };
  const check = (entry) => {
    if (!same(entry.snapshot, fs.fstatSync(entry.fd, {bigint: true})) ||
        !same(entry.snapshot, fs.statSync(entry.path, {bigint: true}))) throw fail("stale_source");
  };
  const run = (call) => {
    if (closed) throw fail("closed");
    try {
      entries.forEach(check);
      const result = call();
      entries.forEach(check);
      return result;
    } catch (error) {try{close();}catch{} throw error;}
  };
  try {
    const sources = files.map(file => {
      const name = path.basename(file);
      const fd = fs.openSync(file, "r");
      try {
        const snapshot = fs.fstatSync(fd, {bigint: true});
        if (!snapshot.isFile()) throw fail("invalid_argument");
        const entry = {fd, path: file, snapshot};
        entries.push(entry);
        const read = cachedRead(snapshot.size, (offset, length) => {
          if (length > 1048576 || offset < 0n || offset + BigInt(length) > snapshot.size)
            throw fail("resource_limit");
          const data = new Uint8Array(length);
          for (let done=0;done<length;) {
            const read=fs.readSync(fd,data,done,length-done,offset+BigInt(done));
            if(read===0)throw fail("truncated");
            done+=read;
          }
          return data;
        });
        return [name, snapshot.size, read];
      } catch (error) {
        if (!entries.some(entry=>entry.fd===fd)) fs.closeSync(fd);
        throw error;
      }
    });
    // Every operation (including open) verifies all companion identities
    // before and after. Reads stay private until the second check passes.
    // Per-read stat calls would repeat the same validation millions of times.
    entries.forEach(check);
    session = new Session(primary, sources,codepage);
    entries.forEach(check);
    const api = {
      info: () => run(()=>session.info()),
      getPgn: (id, annotations=true) => {requireId(id);if(typeof annotations!=="boolean")throw fail("invalid_argument");return run(()=>session.getPgn(id, annotations));},
      queryFirstPage: (atoms,limit) => {requirePage(0n,limit);return run(()=>session.queryFirstPage(JSON.stringify(atoms),limit));},
      queryFirstPageJson: (json,limit) => {requirePage(0n,limit);return run(()=>session.queryFirstPage(json,limit));},
      queryNextPage: (limit) => {requirePage(0n,limit);return run(()=>session.queryNextPage(limit));},
      getStartBoard96: (id) => {requireId(id);return run(()=>session.getStartBoard96(id));},
      openingStatistics: (board,atoms=[]) => {if(!(board instanceof Uint8Array)||board.length!==96)throw fail("invalid_argument");return run(()=>session.openingStatistics(board,JSON.stringify(atoms)));},
      openingStatisticsJson: (board,json) => run(()=>session.openingStatistics(board,json)),
      liveGameIds:(first,last)=>run(()=>session.liveGameIds(first,last)),
      getPgnBatch: (ids) => run(()=>session.getPgnBatch(ids)),
      importBatch:(first,limit)=>run(()=>session.importBatch(first,limit)),
      getRecordJson: (id) => {requireId(id);return run(()=>session.getRecordJson(id));},
      getMoves: (id) => {requireId(id);return run(()=>session.getMoves(id));},
      pageIds: (offset, limit) => {requirePage(offset,limit);return run(()=>session.pageIds(offset, limit));},
      close
    };
    return {...api,exportPgn:(ids,options)=>exportPgn(api.getPgnBatch,ids,options)};
  } catch (error) {close();throw error;}
}
