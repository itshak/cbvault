//! Internal single-threaded WASM bridge. Host reads are callback-driven, with
//! opaque per-instance IDs; no JavaScript chess or file-format decoder.
#![cfg(target_arch = "wasm32")]
use cbvault::bridge::{CompanionSet, Database, Filter, GameBuf, IdPagePlan};
use cbvault_format::file::ReadAt;
use js_sys::{Array, Function, Object, Reflect, Uint8Array, Uint16Array};
use std::{cell::RefCell, collections::HashMap, sync::Arc};
use wasm_bindgen::prelude::*;

const MAX_FILES: u32 = 32;
const MAX_READ: usize = 1 << 20;
const MAX_ENGINE_READ: usize = 32 << 20;
const MAX_PAGE: usize = 1024;
const MAX_PGN: usize = 8 << 20;

thread_local! {
    static HOSTS: RefCell<(u32, HashMap<u32, Function>)> = RefCell::new((1, HashMap::new()));
}

#[derive(Debug)]
struct HostRead {
    id: u32,
    size: u64,
}

impl HostRead {
    fn new(size: u64, read: Function) -> Result<Self, JsValue> {
        HOSTS.with_borrow_mut(|(next, hosts)| {
            let id = *next;
            *next = next.checked_add(1).ok_or_else(|| js_error("resource_limit", "too many source handles"))?;
            hosts.insert(id, read);
            Ok(Self { id, size })
        })
    }
}
impl Drop for HostRead {
    fn drop(&mut self) {
        HOSTS.with_borrow_mut(|(_, hosts)| {
            hosts.remove(&self.id);
        });
    }
}
impl ReadAt for HostRead {
    fn size(&self) -> u64 {
        self.size
    }
    fn read_exact_at(&self, offset: u64, dst: &mut [u8]) -> std::io::Result<()> {
        // The engine's single read may cross host block boundaries; each host
        // request is bounded and the externally observable result is exact.
        if dst.len() > MAX_ENGINE_READ {
            return Err(std::io::Error::other("engine read size limit exceeded"));
        }
        let mut staging = Vec::new();
        staging.try_reserve_exact(dst.len()).map_err(|_| std::io::Error::other("read allocation failed"))?;
        staging.resize(dst.len(), 0);
        let callback = HOSTS
            .with_borrow(|(_, hosts)| hosts.get(&self.id).cloned())
            .ok_or_else(|| std::io::Error::other("closed source"))?;
        for (n, chunk) in staging.chunks_mut(MAX_READ).enumerate() {
            let at =
                offset.checked_add((n * MAX_READ) as u64).ok_or_else(|| std::io::Error::other("offset overflow"))?;
            let value = callback
                .call2(&JsValue::NULL, &JsValue::from(at), &JsValue::from(chunk.len() as u32))
                .map_err(|_| std::io::Error::other("host read failed"))?;
            let bytes =
                value.dyn_into::<Uint8Array>().map_err(|_| std::io::Error::other("host read did not return bytes"))?;
            if bytes.length() as usize != chunk.len() {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
            }
            bytes.copy_to(chunk);
        }
        dst.copy_from_slice(&staging);
        Ok(())
    }
}

fn js_error(code: &str, message: &str) -> JsValue {
    let error = js_sys::Error::new(message);
    let _ = Reflect::set(&error, &"code".into(), &code.into());
    error.into()
}
fn engine(error: cbvault_format::error::Error) -> JsValue {
    // No user-selected native paths or underlying exception strings leave
    // the bridge. More detailed typed error mapping is a release gate.
    let code = match error {
        cbvault_format::error::Error::MissingFile { .. } => "missing_companion",
        cbvault_format::error::Error::Truncated { .. } => "truncated",
        cbvault_format::error::Error::Io { .. } => "source_read",
        _ => "invalid_database",
    };
    js_error(code, code)
}
fn set(object: &Object, key: &str, value: &JsValue) -> Result<(), JsValue> {
    Reflect::set(object, &key.into(), value)?;
    Ok(())
}

/// Internal session. JavaScript wrappers own and close all host descriptors;
/// the Rust object owns the native immutable database and scratch.
#[wasm_bindgen]
pub struct Session {
    db: Database,
    game: GameBuf,
}

#[wasm_bindgen]
impl Session {
    /// Open explicit companion tuples `[name, bigint size, read(offset,len)]`.
    #[wasm_bindgen(constructor)]
    pub fn new(primary: String, sources: Array) -> Result<Session, JsValue> {
        if sources.length() > MAX_FILES {
            return Err(js_error("resource_limit", "too many companions"));
        }
        let mut items: Vec<(String, Arc<dyn ReadAt>)> = Vec::new();
        for source in sources.iter() {
            let tuple = source.dyn_into::<Array>().map_err(|_| js_error("invalid_argument", "invalid source"))?;
            let name = tuple.get(0).as_string().ok_or_else(|| js_error("invalid_argument", "invalid name"))?;
            if name.len() > 1024 {
                return Err(js_error("resource_limit", "companion name too long"));
            }
            let size = u64::try_from(tuple.get(1)).map_err(|_| js_error("invalid_argument", "invalid bigint size"))?;
            let read = tuple
                .get(2)
                .dyn_into::<Function>()
                .map_err(|_| js_error("invalid_argument", "invalid read callback"))?;
            items.push((name, Arc::new(HostRead::new(size, read)?)));
        }
        let db = Database::open_source(CompanionSet::new(&primary, items).map_err(engine)?).map_err(engine)?;
        Ok(Self { db, game: GameBuf::new() })
    }

    /// Immutable dataset generation and raw record slots.
    pub fn info(&self) -> Result<Object, JsValue> {
        let obj = Object::new();
        set(&obj, "generation", &self.db.generation().as_str().into())?;
        set(&obj, "records", &self.db.records().into())?;
        Ok(obj)
    }

    /// Core one-game checked PGN export; bounded response. Full streaming
    /// range export and end-to-end resource gates are not yet admitted.
    #[wasm_bindgen(js_name = getPgn)]
    pub fn get_pgn(&mut self, id: u32, annotations: bool) -> Result<String, JsValue> {
        if id == 0 {
            return Err(js_error("invalid_argument", "game IDs are one-based"));
        }
        let pgn = self.db.game_pgn_with(id, &mut self.game, annotations).map_err(engine)?;
        if pgn.len() > MAX_PGN {
            return Err(js_error("resource_limit", "PGN response exceeds limit"));
        }
        Ok(pgn)
    }

    /// Mainline move words from the actual native move decoder.
    #[wasm_bindgen(js_name = getMoves)]
    pub fn get_moves(&mut self, id: u32) -> Result<Uint16Array, JsValue> {
        if id == 0 {
            return Err(js_error("invalid_argument", "game IDs are one-based"));
        }
        let game = self.db.game_with(id, &mut self.game, false).map_err(engine)?;
        Ok(Uint16Array::from(game.moves))
    }

    /// Exact source-order IDs and total (bounded page; no JS post-filter).
    #[wasm_bindgen(js_name = pageIds)]
    pub fn page_ids(&self, offset: u64, limit: usize) -> Result<Object, JsValue> {
        if limit > MAX_PAGE {
            return Err(js_error("resource_limit", "page limit exceeds maximum"));
        }
        let page = IdPagePlan::new(&self.db, &Filter::All, 1).map_err(engine)?.page(offset, limit).map_err(engine)?;
        let obj = Object::new();
        set(&obj, "ids", &js_sys::Uint32Array::from(page.ids()).into())?;
        set(&obj, "total", &JsValue::from(page.stats().matches))?;
        Ok(obj)
    }
}
