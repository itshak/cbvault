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

#[derive(serde::Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum QueryAtom {
    Elo { side: Side, min: Option<u32>, max: Option<u32> },
    Text { field: Field, mode: MatchMode, value: String },
    Position { board96: Vec<u8>, all_variations: bool },
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Side {
    White,
    Black,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Field {
    White,
    Black,
    Event,
    Site,
    Eco,
    Annotator,
    Source,
}
#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum MatchMode {
    Prefix,
    Contains,
    Exact,
}

fn parse_query(json: &str) -> Result<chessdb::query::Query, JsValue> {
    use chessdb::{
        metadata::{PlayerSide, RatingKind, TextField},
        query::{Expr, MetadataAtom, Query, RecordAtom},
        text::TextMatch,
    };
    if json.len() > 8192 {
        return Err(js_error("resource_limit", "query input exceeds limit"));
    }
    let atoms: Vec<QueryAtom> =
        serde_json::from_str(json).map_err(|_| js_error("invalid_argument", "invalid query"))?;
    if atoms.len() > 16 {
        return Err(js_error("invalid_argument", "query allows at most 16 atoms"));
    }
    if atoms.is_empty() {
        return Ok(Query::new(Expr::True));
    }
    let mut terms = Vec::with_capacity(atoms.len());
    for atom in atoms {
        let atom = match atom {
            QueryAtom::Position { board96, all_variations } => {
                use chessdb::query::{BoardAtom, ExactPosition, PositionSearch, VariationScope, Window};
                let board = gigachess::Board::from_board96(&board96)
                    .map_err(|_| js_error("invalid_argument", "invalid Board96"))?;
                let window = Window::new(
                    1,
                    u16::MAX,
                    1,
                    chessdb::MoveNumbering::Relative,
                    if all_variations { VariationScope::AllVariations } else { VariationScope::Mainline },
                )
                .map_err(|_| js_error("invalid_argument", "invalid window"))?;
                terms.push(Expr::atom(RecordAtom::Exists(
                    PositionSearch::new(Expr::atom(BoardAtom::Exact(ExactPosition::from_board(&board))), window)
                        .map_err(|_| js_error("invalid_argument", "invalid position"))?,
                )));
                continue;
            }
            QueryAtom::Elo { side, min, max } => {
                if min.is_none() && max.is_none() || min.zip(max).is_some_and(|(a, b)| a > b) {
                    return Err(js_error("invalid_argument", "invalid rating range"));
                }
                MetadataAtom::Rating {
                    side: match side {
                        Side::White => PlayerSide::White,
                        Side::Black => PlayerSide::Black,
                    },
                    kind: RatingKind::ELO,
                    min,
                    max,
                }
            }
            QueryAtom::Text { field, mode, value } => {
                if value.is_empty() || value.len() > 1024 {
                    return Err(js_error("invalid_argument", "invalid search text"));
                }
                MetadataAtom::Text {
                    field: match field {
                        Field::White => TextField::White,
                        Field::Black => TextField::Black,
                        Field::Event => TextField::Event,
                        Field::Site => TextField::Site,
                        Field::Eco => TextField::Eco,
                        Field::Annotator => TextField::Annotator,
                        Field::Source => TextField::Source,
                    },
                    mode: match mode {
                        MatchMode::Prefix => TextMatch::Prefix,
                        MatchMode::Contains => TextMatch::Contains,
                        MatchMode::Exact => TextMatch::Exact,
                    },
                    value,
                }
            }
        };
        terms.push(Expr::atom(RecordAtom::Metadata(atom)));
    }
    Ok(Query::new(Expr::All(terms)))
}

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
    fn max_read_span(&self) -> usize {
        MAX_ENGINE_READ
    }
    fn read_exact_at(&self, offset: u64, dst: &mut [u8]) -> std::io::Result<()> {
        // The engine's single read may cross host block boundaries; each host
        // request is bounded and the externally observable result is exact.
        if dst.len() > MAX_ENGINE_READ {
            return Err(std::io::Error::other("engine read size limit exceeded"));
        }
        let callback = HOSTS
            .with_borrow(|(_, hosts)| hosts.get(&self.id).cloned())
            .ok_or_else(|| std::io::Error::other("closed source"))?;
        let read = |at: u64, chunk: &mut [u8]| -> std::io::Result<()> {
            let value = callback
                .call2(&JsValue::NULL, &JsValue::from(at), &JsValue::from(chunk.len() as u32))
                .map_err(|_| std::io::Error::other("host read failed"))?;
            let bytes =
                value.dyn_into::<Uint8Array>().map_err(|_| std::io::Error::other("host read did not return bytes"))?;
            if bytes.length() as usize != chunk.len() {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            // Once length has been checked, this copy cannot fail.
            bytes.copy_to(chunk);
            Ok(())
        };
        if dst.len() <= MAX_READ {
            // No staging copy or allocation for the overwhelmingly common
            // bounded single host read; destination is untouched on failure.
            return read(offset, dst);
        }
        // Multi-chunk reads still stage atomically so a later host failure
        // never changes the caller's partially filled destination.
        let mut staging = Vec::new();
        staging.try_reserve_exact(dst.len()).map_err(|_| std::io::Error::other("read allocation failed"))?;
        staging.resize(dst.len(), 0);
        for (n, chunk) in staging.chunks_mut(MAX_READ).enumerate() {
            let at =
                offset.checked_add((n * MAX_READ) as u64).ok_or_else(|| std::io::Error::other("offset overflow"))?;
            read(at, chunk)?;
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
        cbvault_format::error::Error::Io { source, .. } if source.kind() == std::io::ErrorKind::InvalidInput => {
            "resource_limit"
        }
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
    db: Arc<Database>,
    game: GameBuf,
    query: cbvault::query::OwnedNativeQuerySession,
    cursor: Option<(chessdb::query::Query, chessdb::query::Cursor)>,
}

#[wasm_bindgen]
impl Session {
    /// Open explicit companion tuples `[name, bigint size, read(offset,len)]`.
    #[wasm_bindgen(constructor)]
    pub fn new(primary: String, sources: Array, legacy_codepage: u16) -> Result<Session, JsValue> {
        use cbvault_format::codepage::CodePage;
        let codepage = match legacy_codepage {
            1252 => CodePage::WESTERN,
            1253 => CodePage::GREEK,
            _ => return Err(js_error("unsupported_encoding", "unsupported legacy encoding")),
        };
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
        let db = Database::open_source_with_codepage(CompanionSet::new(&primary, items).map_err(engine)?, codepage)
            .map_err(engine)?;
        let db = Arc::new(db);
        let query = cbvault::query::OwnedNativeQuerySession::new(db.clone())
            .map_err(|_| js_error("query_failed", "query initialization failed"))?;
        Ok(Self { db, game: GameBuf::new(), query, cursor: None })
    }

    /// Immutable dataset generation and raw record slots.
    pub fn info(&self) -> Result<Object, JsValue> {
        let obj = Object::new();
        set(&obj, "generation", &self.db.generation().as_str().into())?;
        set(&obj, "records", &self.db.records().into())?;
        set(&obj, "legacyCodepage", &self.db.legacy_codepage().number().into())?;
        let memory = wasm_bindgen::memory().dyn_into::<js_sys::WebAssembly::Memory>()?;
        let buffer = memory.buffer().dyn_into::<js_sys::ArrayBuffer>()?;
        set(&obj, "linearMemoryBytes", &buffer.byte_length().into())?;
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

    /// A bounded prefix of up to 128 explicit IDs, using the same native
    /// emitter. Never split a record at the Rust/host boundary.
    #[wasm_bindgen(js_name = getPgnBatch)]
    pub fn get_pgn_batch(&mut self, ids: &[u32]) -> Result<Object, JsValue> {
        if ids.is_empty() || ids.len() > 128 || ids.contains(&0) {
            return Err(js_error("invalid_argument", "invalid PGN batch"));
        }
        let mut bytes = Vec::new();
        let mut consumed = 0;
        for &id in ids {
            let game = self
                .db
                .game_pgn_view_with_options(id, &mut self.game, true, cbvault::pgn::PgnOptions::default())
                .map_err(engine)?;
            if game.len() > MAX_PGN {
                return Err(js_error("resource_limit", "PGN response exceeds limit"));
            }
            if bytes.len().checked_add(game.len()).is_none_or(|len| len > MAX_PGN) {
                break;
            }
            bytes.try_reserve(game.len()).map_err(|_| js_error("resource_limit", "PGN batch allocation failed"))?;
            bytes.extend_from_slice(game.as_bytes());
            consumed += 1;
        }
        let result = Object::new();
        set(&result, "bytes", &Uint8Array::from(bytes.as_slice()).into())?;
        set(&result, "consumed", &JsValue::from(consumed))?;
        Ok(result)
    }

    /// Bounded import-oriented raw slot scan. Deleted and non-game records,
    /// and isolated invalid move/content records, are explicitly counted;
    /// source I/O/truncation is fatal rather than falsely reported as skipped.
    #[wasm_bindgen(js_name = importBatch)]
    pub fn import_batch(&mut self, first: u32, limit: u32) -> Result<Object, JsValue> {
        use cbvault_format::{error::Error, game::RecordKind};
        if first == 0 || limit == 0 || limit > 128 {
            return Err(js_error("invalid_argument", "invalid import batch"));
        }
        let end = first.saturating_add(limit - 1).min(self.db.records());
        let games = Array::new();
        let failures = Array::new();
        let (mut deleted, mut non_game, mut invalid, mut scanned, mut size) = (0u32, 0u32, 0u32, 0u32, 0usize);
        for id in first..=end {
            let header = self.db.header_ref(id).map_err(engine)?;
            if header.is_deleted() {
                deleted += 1;
            } else if header.kind() != RecordKind::Game {
                non_game += 1;
            } else {
                match self.db.game_pgn_with(id, &mut self.game, true) {
                    Ok(pgn) => {
                        if pgn.len() > MAX_PGN {
                            return Err(js_error("resource_limit", "single game exceeds import budget"));
                        }
                        if size.checked_add(pgn.len()).is_none_or(|n| n > MAX_PGN) {
                            break;
                        }
                        size += pgn.len();
                        let game = Object::new();
                        set(&game, "id", &id.into())?;
                        set(&game, "pgn", &pgn.into())?;
                        games.push(&game);
                    }
                    Err(Error::Move { .. } | Error::Corrupt { .. }) => {
                        invalid += 1;
                        let error = Object::new();
                        set(&error, "id", &id.into())?;
                        set(&error, "code", &"invalid_record".into())?;
                        failures.push(&error);
                    }
                    Err(error) => return Err(engine(error)),
                }
            }
            scanned += 1;
        }
        let result = Object::new();
        let next = u64::from(first) + u64::from(scanned);
        set(
            &result,
            "next",
            &if next > u64::from(self.db.records()) { JsValue::NULL } else { JsValue::from(next as u32) },
        )?;
        set(&result, "scanned", &scanned.into())?;
        set(&result, "games", &games.into())?;
        set(&result, "deleted", &deleted.into())?;
        set(&result, "nonGame", &non_game.into())?;
        set(&result, "invalid", &invalid.into())?;
        set(&result, "failures", &failures.into())?;
        Ok(result)
    }

    /// Canonical ChessDB logical record with full available tree and coverage.
    /// JSON is returned intact (no JavaScript coercion of native values).
    #[wasm_bindgen(js_name = getRecordJson)]
    pub fn get_record_json(&self, id: u32) -> Result<String, JsValue> {
        if id == 0 {
            return Err(js_error("invalid_argument", "game IDs are one-based"));
        }
        let record = self
            .db
            .playable_record(chessdb::GameId::from(id), &chessdb::record::Cancel::default())
            .map_err(|_| js_error("record_unavailable", "record unavailable"))?;
        // Stream serialization into a capped writer before any response
        // allocation beyond the admitted byte budget.
        struct Capped(Vec<u8>);
        impl std::io::Write for Capped {
            fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
                if self.0.len().checked_add(bytes.len()).is_none_or(|n| n > MAX_PGN) {
                    return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "record response exceeds limit"));
                }
                self.0.try_reserve(bytes.len()).map_err(|_| std::io::Error::other("allocation failed"))?;
                self.0.extend_from_slice(bytes);
                Ok(bytes.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut output = Capped(Vec::new());
        serde_json::to_writer(&mut output, &record).map_err(|e| {
            if e.is_io() {
                js_error("resource_limit", "record response exceeds limit")
            } else {
                js_error("record_unavailable", "serialization failed")
            }
        })?;
        let json = String::from_utf8(output.0).map_err(|_| js_error("record_unavailable", "invalid serialization"))?;
        Ok(json)
    }

    /// The same native logical record's checked start position as Board96.
    #[wasm_bindgen(js_name = getStartBoard96)]
    pub fn get_start_board96(&self, id: u32) -> Result<Uint8Array, JsValue> {
        if id == 0 {
            return Err(js_error("invalid_argument", "game IDs are one-based"));
        }
        let record = self
            .db
            .playable_record(chessdb::GameId::from(id), &chessdb::record::Cancel::default())
            .map_err(|_| js_error("record_unavailable", "record unavailable"))?;
        let board =
            record.record.game.start.board().map_err(|_| js_error("record_unavailable", "invalid start board"))?;
        let bytes = board.to_board96().map_err(|_| js_error("record_unavailable", "invalid Board96"))?;
        Ok(Uint8Array::from(bytes.as_slice()))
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

    /// Qualified initial metadata filter subset, executed entirely by ChessDB
    /// and CBVault's native query engine. Returns a first page and exact total.
    #[wasm_bindgen(js_name = queryFirstPage)]
    pub fn query_first_page(&mut self, query_json: &str, limit: usize) -> Result<Object, JsValue> {
        self.cursor = None;
        let query = parse_query(query_json)?;
        self.query_page(query, None, limit)
    }

    /// Continue only the last successful query on this unchanged open session.
    /// No cursor value can be transferred to another source or query.
    #[wasm_bindgen(js_name = queryNextPage)]
    pub fn query_next_page(&mut self, limit: usize) -> Result<Object, JsValue> {
        let (query, cursor) = self.cursor.take().ok_or_else(|| js_error("no_cursor", "no query continuation"))?;
        self.query_page(query, Some(cursor), limit)
    }

    /// Exact first-mainline continuation buckets, native ChessDB semantics.
    /// All counts and rating sums cross the JS boundary as BigInt.
    #[wasm_bindgen(js_name = openingStatistics)]
    pub fn opening_statistics(&self, board96: &[u8], query_json: &str) -> Result<Object, JsValue> {
        let board =
            gigachess::Board::from_board96(board96).map_err(|_| js_error("invalid_argument", "invalid Board96"))?;
        let query = parse_query(query_json)?;
        let stats = self
            .query
            .opening_statistics(
                &query,
                &chessdb::query::ExactPosition::from_board(&board),
                chessdb::query::Cancellation::default(),
            )
            .map_err(|_| js_error("query_failed", "native explorer failed"))?;
        let result = Object::new();
        set(&result, "total", &JsValue::from(stats.total))?;
        let rows = Array::new();
        for (word, s) in stats.continuations {
            let row = Object::new();
            set(&row, "move", &word.map(JsValue::from).unwrap_or(JsValue::NULL))?;
            for (key, n) in [
                ("count", s.count),
                ("whiteWins", s.white_wins),
                ("blackWins", s.black_wins),
                ("draws", s.draws),
                ("bothLost", s.both_lost),
                ("unfinished", s.unfinished),
                ("unscored", s.unscored),
            ] {
                set(&row, key, &JsValue::from(n))?;
            }
            for (key, numbers) in [("ratingSum", s.rating_sum), ("ratingCount", s.rating_count)] {
                let pair = Array::new();
                for n in numbers {
                    pair.push(&JsValue::from(n));
                }
                set(&row, key, &pair.into())?;
            }
            rows.push(&row);
        }
        set(&result, "rows", &rows.into())?;
        Ok(result)
    }

    /// Bounded raw record range (inclusive, one-based), returning only live
    /// game IDs. Unlike ranked queries this visits each requested slot once.
    #[wasm_bindgen(js_name = liveGameIds)]
    pub fn live_game_ids(&self, first: u32, last: u32) -> Result<js_sys::Uint32Array, JsValue> {
        if first == 0 || last < first || u64::from(last) - u64::from(first) + 1 > MAX_PAGE as u64 {
            return Err(js_error("invalid_argument", "invalid raw record span"));
        }
        let scan = cbvault::bridge::scan_ids_range(&self.db, first, last, &Filter::All, 1).map_err(engine)?;
        Ok(js_sys::Uint32Array::from(scan.ids()))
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

impl Session {
    fn query_page(
        &mut self,
        query: chessdb::query::Query,
        cursor: Option<chessdb::query::Cursor>,
        limit: usize,
    ) -> Result<Object, JsValue> {
        use chessdb::query::{Cancellation, PageRequest};
        let mut request =
            PageRequest::new(limit).map_err(|_| js_error("invalid_argument", "invalid page limit"))?.with_total();
        if let Some(cursor) = cursor {
            request = request.after(cursor);
        }
        let page = self
            .query
            .page(&query, &request, Cancellation::default())
            .map_err(|_| js_error("query_failed", "native query failed"))?;
        let ids = page
            .ids
            .into_iter()
            .map(u32::try_from)
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| js_error("query_failed", "invalid native game id"))?;
        let obj = Object::new();
        set(&obj, "ids", &js_sys::Uint32Array::from(ids.as_slice()).into())?;
        set(&obj, "total", &JsValue::from(page.exact_total.ok_or_else(|| js_error("query_failed", "missing total"))?))?;
        set(&obj, "hasMore", &page.next.is_some().into())?;
        self.cursor = page.next.map(|cursor| (query, cursor));
        Ok(obj)
    }
}
