//! Converting a database by streaming every game to a consumer sink.
//!
//! Two paths, one contract. [`for_each_game`] walks the set on the calling
//! thread, one record at a time, through buffers it reuses from game to game.
//! [`convert_parallel`] cuts the id space into 8,192-record chunks, gives every
//! worker its own buffers, and has one writer stage deliver the chunks in
//! game-number order — so the sink sees the same games, in the same order, with
//! the same payloads, at one thread or ten.
//!
//! The ordering is not a convenience. A converted target has monotonic row ids,
//! dedup compares against what is already indexed, and a position index maps a
//! hash to `(game_id, ply)`; all three want a single ordered write, and a sink
//! called in completion order would have to sort, which is the work this
//! avoids. The cost is that at most one wave of chunks is in flight, which is
//! what keeps the *arena* memory a few MiB per worker instead of a database's
//! worth of `moves2`.
//!
//! Arenas are not the whole footprint: every database file read is
//! memory-mapped by default, so a full-database pass faults the touched files
//! into resident memory on top of the arenas (1.9 GB on the reference set
//! with the `.cbj` skipped, 3.2 GB with it forced). `CBVAULT_NO_MMAP=1`
//! selects plain reads instead: buffer-sized residency (~30–110 MB) for
//! roughly a quarter more wall time. See `Wide::open_auto` for the `.cbj`
//! skip below 2^32.
//!
//! Neither path allocates per game. The sequential path reuses one moves
//! buffer, one key buffer and one set of name buffers
//! ([`crate::GameBuf`]); the parallel path gives each chunk the same buffers and
//! recycles them across waves, and a chunk's decoded payload is written out
//! before its buffers are reused.

use cbvault_format::cbh::GameAnnotations;
use cbvault_format::cbh::moves::GameMoves;
use cbvault_format::error::{Error, Result};
use cbvault_format::file::DbFile;
use cbvault_format::game::RecordKind;

use super::Generation;
use super::sink::GameHeaderRef;
use super::walk::{self, GameBuf, game_ref};
use super::{Database, GameSink};

/// What a conversion delivered.
///
/// `complete` is `true` unless the walk stopped early at the sink's
/// [`GameSink::cancelled`]: a cancelled run's games are a prefix of the
/// answer, never the whole of it, and this is what says so — the same
/// contract [`PositionSearch::complete`](super::PositionSearch::complete)
/// keeps for the position replay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConvertStats {
    /// Records walked.
    pub records: u64,
    /// Games handed to the sink.
    pub games: u64,
    /// Guiding texts and other records that are not games.
    pub skipped: u64,
    /// Main-line plies decoded.
    pub plies: u64,
    /// Position keys emitted, which is one more per keyed game than it has
    /// plies: the start position heads each game's sequence.
    pub keys: u64,
    /// Games the walk could not decode, each also reported to
    /// [`GameSink::failed`].
    pub failures: u64,
    /// Whether the walk ran to the end. `false` after a cancel.
    pub complete: bool,
}

/// The `.cbg` record at `at`, borrowed from the memory map where the file is
/// mapped and read into `scratch` where it is not.
///
/// The record is `[u8 flags][u24 size]`, the size covering those four bytes, so
/// the head is read first and the whole record is then one borrow — no
/// allocation, and no second read, on either path.
/// A mapped classic move frame with the same length checks as the
/// positioned reader. Unmapped or out-of-range bytes use the existing
/// reader, preserving its exact error classification.
#[inline]
pub(crate) fn mapped_move_record(moves: &DbFile, at: u64) -> Result<Option<&[u8]>> {
    let Some(mapping) = moves.as_slice() else {
        return Ok(None);
    };
    let Some(tail) = usize::try_from(at).ok().and_then(|start| mapping.get(start..)) else {
        return Ok(None);
    };
    let Some(head) = tail.get(..4) else {
        return Ok(None);
    };
    let size = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
    if size < 4 {
        return Err(Error::corrupt(moves.path(), at, format!("move record size {size} is smaller than its head")));
    }
    Ok(tail.get(..size))
}

pub(crate) fn move_record<'a>(moves: &'a DbFile, at: u64, scratch: &'a mut Vec<u8>) -> Result<&'a [u8]> {
    let head = match moves.slice_at(at, 4) {
        Some(head) => [head[0], head[1], head[2], head[3]],
        None => {
            scratch.clear();
            scratch.resize(4, 0);
            moves.read_into(at, scratch)?;
            [scratch[0], scratch[1], scratch[2], scratch[3]]
        }
    };
    let size = u32::from_be_bytes([0, head[1], head[2], head[3]]) as usize;
    if size < 4 {
        return Err(Error::corrupt(moves.path(), at, format!("move record size {size} is smaller than its head")));
    }
    if let Some(slice) = moves.slice_at(at, size) {
        return Ok(slice);
    }
    scratch.clear();
    scratch.resize(size, 0);
    moves.read_into(at, scratch)?;
    Ok(scratch)
}

/// One walk's reusable state: the sink's buffers, the scratch a record is read
/// into when the file is not mapped, and what the sink asked for.
struct Walker<'db> {
    db: &'db Database,
    buf: GameBuf,
    record: Vec<u8>,
    native_frames: Option<cbvault_format::twocbh::segment::SegmentReader<'db>>,
    want_annotations: bool,
}

impl<'db> Walker<'db> {
    /// A walker for `db`, set up for what `sink` needs.
    fn new(db: &'db Database, sink: &impl GameSink) -> Walker<'db> {
        let mut buf = GameBuf::with_capacity(walk::DEFAULT_PLY_ROOM);
        buf.set_wants(sink.wants_keys(), sink.wants_annotations());
        Walker { db, buf, record: Vec::new(), native_frames: None, want_annotations: sink.wants_annotations() }
    }

    /// Hands one game to the sink, or reports it as failed.
    ///
    /// A game that cannot be decoded is never a panic and never ends the walk:
    /// the sink's `failed` is called with the typed error and the next record
    /// is read, which is what a damaged 1.25 GB `.cbg` needs.
    fn one(&mut self, header: GameHeaderRef<'_>, at: u64, sink: &mut impl GameSink) -> Result<bool> {
        let id = header.id();
        if self.db.generation() == Generation::TwoCbh {
            return self.one_v2(header, at, sink);
        }
        let record = match move_record(self.db.moves()?, at, &mut self.record) {
            Ok(record) => record,
            Err(e) => return self.failed(id, e, sink),
        };
        let game = match GameMoves::parse(&self.db.members().moves, record) {
            Ok(game) => game,
            Err(e) => return self.failed(id, e, sink),
        };
        if let Err(e) = self.buf.walk(id, at, &game) {
            return self.failed(id, e, sink);
        }
        walk::resolve_names(
            &header.as_classic().expect("classic walker header"),
            self.db.require_classic_entities()?,
            &mut self.buf,
        )?;
        let view = match self.buf.view(id, header, self.db, self.want_annotations) {
            Ok(view) => view,
            Err(e) => {
                sink.failed(id, &e);
                return Ok(false);
            }
        };
        sink.game(view);
        Ok(true)
    }

    fn one_v2(&mut self, header: GameHeaderRef<'_>, at: u64, sink: &mut impl GameSink) -> Result<bool> {
        let id = header.id();
        if self.native_frames.is_none() {
            match self.db.moves_segment() {
                Ok(seg) => {
                    self.native_frames = Some(cbvault_format::twocbh::segment::SegmentReader::new(seg, 64 * 1024))
                }
                Err(e) => return self.failed(id, e, sink),
            }
        }
        let seg_rec = match self.native_frames.as_mut().expect("initialized").record(at) {
            Ok(r) => r,
            Err(e) => return self.failed(id, e, sink),
        };
        let game =
            match cbvault_format::twocbh::moves::GameMoves::from_record(&self.db.members().moves, seg_rec.record()) {
                Ok(game) => game,
                Err(e) => return self.failed(id, e, sink),
            };
        if let Err(e) = self.buf.walk_v2(id, at, &game) {
            return self.failed(id, e, sink);
        }
        if let Some(entities_v2) = self.db.entity_source().as_twocbh()
            && let Err(e) =
                walk::resolve_names_v2(header.as_twocbh().expect("native header"), entities_v2, &mut self.buf)
        {
            return self.failed(id, e, sink);
        }
        let view = match self.buf.view(id, header, self.db, self.want_annotations) {
            Ok(view) => view,
            // A requested but unreadable 2CBA annotation is a failed game,
            // not a successful bare move list.
            Err(e) => return self.failed(id, e, sink),
        };
        sink.game(view);
        Ok(true)
    }

    /// Reports a game the walk could not decode and carries on.
    fn failed(&mut self, id: u32, error: Error, sink: &mut impl GameSink) -> Result<bool> {
        sink.failed(id, &error);
        Ok(false)
    }
}

/// The annotations of `header`, borrowed from the mapped `.cba` or read into
/// `scratch`, and `None` when the sink did not ask for them or the file is not
/// there.
pub(crate) fn annotations_of<'a>(
    db: &'a Database,
    header: &cbvault_format::cbh::GameHeaderRef<'_>,
    scratch: &'a mut Vec<u8>,
) -> Result<Option<GameAnnotations<'a>>> {
    let file = db.annotations()?;
    Ok(Some(file.of_ref(header, db.wide(), scratch)?))
}

/// Converts the whole database into `sink`, on the calling thread.
///
/// One game at a time, in game-number order, through buffers that are reused
/// from game to game: one `moves2` line, one key sequence, one set of name
/// strings, one scratch for a move record. A sink that records nothing but a
/// count sees no allocation at all in the hot path, which the test in
/// `tests.rs` asserts with a counting allocator.
///
/// What the walk keeps is decided once, from the sink: no keys means the fast
/// `play_fast` make, keys means the hash-maintaining `play_hashed`, and
/// annotations off means the `.cba` file is never opened.
pub fn for_each_game(db: &Database, sink: &mut impl GameSink) -> Result<ConvertStats> {
    for_each_range(db, 1, db.records(), sink)
}

/// [`for_each_game`] over the game numbers `first..=last`, so a caller can
/// convert part of a set — a range it has already decided it wants, or the slice
/// a benchmark measures.
pub fn for_each_range(db: &Database, first: u32, last: u32, sink: &mut impl GameSink) -> Result<ConvertStats> {
    let mut stats = ConvertStats { complete: true, ..ConvertStats::default() };
    let mut walker = Walker::new(db, sink);
    for_each_record(db, first, last.min(db.records()), sink, &mut walker, &mut stats)?;
    Ok(stats)
}

/// Walks every record of `db` in id order, handing games to `walker`.
///
/// Cooperative cancellation: `sink.cancelled()` is asked before each record,
/// and a `true` answer stops the walk with the stats gathered so far and
/// `complete: false`. One predictable branch per record, outside the decode.
fn for_each_record(
    db: &Database,
    first: u32,
    last: u32,
    sink: &mut impl GameSink,
    walker: &mut Walker<'_>,
    stats: &mut ConvertStats,
) -> Result<()> {
    let native = db.generation() == Generation::TwoCbh;
    let mut scratch = Vec::new();
    let mut first = first;
    while first <= last {
        let end = first.saturating_add(511).min(last);
        let mut window = None;
        for id in first..=end {
            if sink.cancelled() {
                stats.complete = false;
                return Ok(());
            }
            stats.records += 1;
            // Read at most 512 headers ahead, and only after cancellation
            // has been checked. A failed speculative read falls back to
            // individual headers, preserving record-level error delivery.
            if id == first && native {
                window = db.v2_header_window(first, end, &mut scratch).ok();
            }
            let header = match window
                .as_ref()
                .and_then(|w| w.get(id))
                .map(GameHeaderRef::from)
                .map_or_else(|| db.header_ref(id), Ok)
            {
                Ok(header) => header,
                Err(e) => {
                    sink.failed(id, &e);
                    stats.failures += 1;
                    continue;
                }
            };
            if !matches!(header.kind(), RecordKind::Game) || header.is_deleted() {
                stats.skipped += 1;
                continue;
            }
            let at = match db.move_offset(&header) {
                Ok(at) => at,
                Err(e) => {
                    sink.failed(id, &e);
                    stats.failures += 1;
                    continue;
                }
            };
            if walker.one(header, at, sink)? {
                stats.games += 1;
                stats.plies += walker.buf.moves().len() as u64;
                stats.keys += walker.buf.keys().len() as u64;
            } else {
                stats.failures += 1;
            }
        }
        if end == last {
            break;
        }
        first = end + 1;
    }
    Ok(())
}

/// The records one chunk holds when the caller gives no batch size: the batch
/// the replay, export and list paths all read at.
pub const DEFAULT_BATCH: u32 = 8192;

// V2 keeps its own bounded per-worker arenas. Classic chunks store 46-byte
// headers; applying those offsets to 192-byte 2CBH headers would corrupt data.
#[derive(Default)]
struct V2Chunk {
    first: u32,
    entries: Vec<V2Entry>,
    text: String,
    moves: Vec<u16>,
    keys: Vec<u64>,
    buf: GameBuf,
    header_scratch: Vec<u8>,
}

struct V2Row {
    header: cbvault_format::twocbh::GameHeader,
    names: [(usize, usize); 9],
    moves: (usize, usize),
    keys: (usize, usize),
    annotated: bool,
    start_chess960: bool,
}

// An inline row avoids one heap allocation per game in the conversion
// hot path. The larger enum is deliberate; the arena is bounded per wave.
#[allow(clippy::large_enum_variant)]
enum V2Entry {
    Skipped,
    Failed(Error),
    Game(V2Row),
}

fn v2_push_text(text: &mut String, value: &str) -> (usize, usize) {
    let at = text.len();
    text.push_str(value);
    (at, value.len())
}

fn v2_span<T>(source: &[T], (at, len): (usize, usize)) -> &[T] {
    &source[at..at + len]
}

fn v2_span_text(source: &str, (at, len): (usize, usize)) -> &str {
    &source[at..at + len]
}

impl V2Chunk {
    fn decode(
        &mut self,
        db: &Database,
        first: u32,
        last: u32,
        want_keys: bool,
        cancelled: &std::sync::atomic::AtomicBool,
    ) {
        self.first = first;
        self.entries.clear();
        self.text.clear();
        self.moves.clear();
        self.keys.clear();
        self.buf.set_wants(want_keys, false);
        let window = db.v2_header_window(first, last, &mut self.header_scratch).ok();
        let mut frames = None;
        for id in first..=last {
            if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                break;
            }
            let header = match window
                .as_ref()
                .and_then(|w| w.get(id))
                .map(GameHeaderRef::from)
                .map_or_else(|| db.header_ref(id), Ok)
            {
                Ok(header) => header,
                Err(e) => {
                    self.entries.push(V2Entry::Failed(e));
                    continue;
                }
            };
            if !matches!(header.kind(), RecordKind::Game) || header.is_deleted() {
                self.entries.push(V2Entry::Skipped);
                continue;
            }
            if frames.is_none() {
                match db.moves_segment() {
                    Ok(seg) => frames = Some(cbvault_format::twocbh::segment::SegmentReader::new(seg, 64 * 1024)),
                    Err(e) => {
                        self.entries.push(V2Entry::Failed(e));
                        continue;
                    }
                }
            }
            let frame = match frames.as_mut().expect("initialized").record(header.moves_offset()) {
                Ok(frame) => frame,
                Err(e) => {
                    self.entries.push(V2Entry::Failed(e));
                    continue;
                }
            };
            let game = match db.game_from_native_frame(header, &mut self.buf, false, frame.record()) {
                Ok(game) => game,
                Err(e) => {
                    self.entries.push(V2Entry::Failed(e));
                    continue;
                }
            };
            let native_header = match game.header.as_twocbh().copied() {
                Some(header) => header,
                None => {
                    self.entries.push(V2Entry::Failed(Error::corrupt(
                        db.base(),
                        u64::from(id),
                        "not a v2 game header",
                    )));
                    continue;
                }
            };
            let names = [
                game.white,
                game.black,
                game.event,
                game.site,
                game.annotator,
                game.source,
                game.start_fen.unwrap_or(""),
                game.analysis_title,
                game.analysis_author,
            ]
            .map(|value| v2_push_text(&mut self.text, value));
            let moves = (self.moves.len(), game.moves.len());
            self.moves.extend_from_slice(game.moves);
            let keys = (self.keys.len(), game.keys.len());
            self.keys.extend_from_slice(game.keys);
            self.entries.push(V2Entry::Game(V2Row {
                header: native_header,
                names,
                moves,
                keys,
                annotated: native_header.annotations_offset() != 0,
                start_chess960: game.start_chess960,
            }));
        }
    }
}

// Keep the validated frame alive across the synchronous callback. Mapped
// frames borrow their source; positioned frames own their read buffer.
fn v2_read_annotations<'a>(
    db: &'a Database,
    offset: u64,
    scratch: &'a mut Vec<u8>,
) -> Result<cbvault_format::twocbh::segment::SegmentRecord<'a>> {
    let seg = db
        .annotations_segment()?
        .ok_or_else(|| Error::corrupt(&db.members().annotations, offset, "referenced 2CBA missing"))?;
    let frame = seg.record_into(offset, scratch)?;
    if frame.record().tag() != cbvault_format::twocbh::annotations::ANNOTATION_TAG {
        return Err(Error::corrupt(&db.members().annotations, offset, "unexpected annotation frame tag"));
    }
    let anns = cbvault_format::twocbh::Annotations::from_record(frame.record());
    for item in anns.iter_items() {
        item?;
    }
    Ok(frame)
}

fn v2_deliver(
    db: &Database,
    sink: &mut impl GameSink,
    chunk: &V2Chunk,
    want_annotations: bool,
    stats: &mut ConvertStats,
    annotation_scratch: &mut Vec<u8>,
) {
    for (index, entry) in chunk.entries.iter().enumerate() {
        if sink.cancelled() {
            stats.complete = false;
            break;
        }
        let id = chunk.first + index as u32;
        stats.records += 1;
        match entry {
            V2Entry::Skipped => {
                stats.skipped += 1;
            }
            V2Entry::Failed(e) => {
                sink.failed(id, e);
                stats.failures += 1;
            }
            V2Entry::Game(row) => {
                let frame = if row.annotated && want_annotations {
                    let result = v2_read_annotations(db, row.header.annotations_offset(), annotation_scratch);
                    match result {
                        Ok(anns) => Some(anns),
                        Err(e) => {
                            sink.failed(id, &e);
                            stats.failures += 1;
                            continue;
                        }
                    }
                } else {
                    None
                };
                let t = &chunk.text;
                let names = walk::Names {
                    white: v2_span_text(t, row.names[0]),
                    black: v2_span_text(t, row.names[1]),
                    event: v2_span_text(t, row.names[2]),
                    site: v2_span_text(t, row.names[3]),
                    annotator: v2_span_text(t, row.names[4]),
                    source: v2_span_text(t, row.names[5]),
                    analysis_title: v2_span_text(t, row.names[7]),
                    analysis_author: v2_span_text(t, row.names[8]),
                };
                let fen = v2_span_text(t, row.names[6]);
                let mut game = game_ref(
                    id,
                    GameHeaderRef::from(row.header),
                    names,
                    (!fen.is_empty()).then_some(fen),
                    row.start_chess960,
                    v2_span(&chunk.moves, row.moves),
                    v2_span(&chunk.keys, row.keys),
                    None,
                );
                game.twocbh_annotations =
                    frame.as_ref().map(|frame| cbvault_format::twocbh::Annotations::from_record(frame.record()));
                sink.game(game);
                stats.games += 1;
                stats.plies += row.moves.1 as u64;
                stats.keys += row.keys.1 as u64;
            }
        }
    }
}

/// True multiworker, bounded, deterministic 2CBH conversion. Workers decode
/// the chess line into recycled arenas; only the calling thread invokes sink.
fn convert_parallel_v2(db: &Database, sink: &mut impl GameSink, threads: usize, batch: u32) -> Result<ConvertStats> {
    if threads <= 1 {
        return for_each_game(db, sink);
    }
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Mutex, mpsc::sync_channel};

    let batch = if batch == 0 { DEFAULT_BATCH } else { batch };
    let ranges = ChunkRanges::new(db.records(), batch);
    let mut stats = ConvertStats { complete: true, ..ConvertStats::default() };
    if ranges.is_empty() {
        return Ok(stats);
    }
    let workers = threads.min(ranges.len());
    let capacity = workers.saturating_mul(2).min(ranges.len()).max(1);
    let want_keys = sink.wants_keys();
    let want_annotations = sink.wants_annotations();
    let cancelled = AtomicBool::new(false);
    // Exactly capacity arenas can be queued, decoding, awaiting order, or
    // being delivered. Reissue one only after ordered synchronous delivery.
    // Dropping both channel endpoints wakes workers on cancellation/panic.
    let (jobs, pending) = sync_channel::<(usize, V2Chunk)>(capacity);
    let pending = Mutex::new(pending);
    let (done, results) = sync_channel::<std::thread::Result<(usize, V2Chunk)>>(capacity);
    let pending = &pending;
    let cancelled = &cancelled;
    let ranges = &ranges;
    let stats_ref = &mut stats;
    std::thread::scope(move |scope| -> Result<()> {
        let stats = stats_ref;
        for _ in 0..workers {
            let done = done.clone();
            // The worker panic is forwarded to the caller rather than
            // leaving a missing ordered slot and a blocked receiver.
            scope.spawn(move || {
                loop {
                    if cancelled.load(Ordering::Relaxed) {
                        break;
                    }
                    let Ok((idx, mut chunk)) = pending.lock().unwrap().recv() else {
                        break;
                    };
                    if cancelled.load(Ordering::Relaxed) {
                        break;
                    }
                    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        let (first, last) = ranges.at(idx);
                        chunk.decode(db, first, last, want_keys, cancelled);
                        (idx, chunk)
                    }));
                    let failed = result.is_err();
                    if done.send(result).is_err() || failed {
                        break;
                    }
                }
            });
        }
        drop(done);
        let mut next = 0;
        let mut expected = 0;
        // Every outstanding index belongs to [expected, next), whose
        // length is bounded by the number of admitted arenas. Ordered
        // delivery makes modulo-capacity slots collision-free.
        let mut ready: Vec<Option<V2Chunk>> = std::iter::repeat_with(|| None).take(capacity).collect();
        let mut annotation_scratch = Vec::new();
        let disconnected = || Error::corrupt(db.base(), 0, "v2 conversion worker disconnected");
        for _ in 0..capacity {
            if sink.cancelled() {
                stats.complete = false;
                break;
            }
            jobs.send((next, V2Chunk::default())).map_err(|_| disconnected())?;
            next += 1;
        }
        while expected < ranges.len() && stats.complete {
            if sink.cancelled() {
                stats.complete = false;
                break;
            }
            if ready[expected % capacity].is_none() {
                match results.recv_timeout(std::time::Duration::from_millis(5)) {
                    Ok(Ok((idx, chunk))) => {
                        let slot = &mut ready[idx % capacity];
                        assert!(slot.is_none(), "live modern chunk ring collision");
                        *slot = Some(chunk);
                    }
                    Ok(Err(panic)) => std::panic::resume_unwind(panic),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Err(disconnected()),
                }
            }
            while expected < ranges.len() {
                let Some(chunk) = ready[expected % capacity].take() else { break };
                v2_deliver(db, sink, &chunk, want_annotations, stats, &mut annotation_scratch);
                if !stats.complete {
                    break;
                }
                expected += 1;
                if next < ranges.len() {
                    jobs.send((next, chunk)).map_err(|_| disconnected())?;
                    next += 1;
                }
            }
        }
        cancelled.store(true, Ordering::Relaxed);
        drop(jobs);
        drop(results);
        Ok(())
    })?;

    Ok(stats)
}

/// The marker in [`Row::err`] for a record that was not reported as failed.
const NO_ERROR: u32 = u32::MAX;

impl Default for Row {
    /// A row that was not failed. The derived one would be `err: 0`, which is
    /// the first error rather than the absence of one.
    fn default() -> Row {
        Row {
            game: false,
            err: NO_ERROR,
            moves: (0, 0),
            keys: (0, 0),
            fen: (0, 0),
            annotated: false,
            start_chess960: false,
        }
    }
}

/// One game inside a chunk: where its payload sits in the chunk's arenas.
#[derive(Clone, Copy, Debug)]
struct Row {
    /// The main line in the chunk's `moves`: an offset and a length.
    moves: (u32, u32),
    /// The position keys in the chunk's `keys`: an offset and a length, empty
    /// when the sink asked for none.
    keys: (u32, u32),
    /// The start FEN in the chunk's `fens`: an offset and a length, empty for
    /// the standard start.
    fen: (u32, u32),
    /// Whether the record is a game the sink should see.
    game: bool,
    /// The index into the chunk's `errors` of the failure, or [`NO_ERROR`].
    err: u32,
    /// Whether the game has an annotation record. The record itself is read
    /// again in the writer stage rather than copied through a worker: it is
    /// borrowed from the mapped `.cba`, so handing it to the sink costs
    /// nothing, and the 209 MB file is only touched at all when the sink asked
    /// for annotations.
    annotated: bool,
    start_chess960: bool,
}

/// What one worker decoded, and what the writer stage reads back out of it.
///
/// A chunk owns its payload, because the writer stage hands it to the sink
/// after the worker is done with it: that is the price of an *ordered* sink
/// called from one thread, and it is why only one wave of chunks is ever in
/// flight. Every arena is cleared and reused, so a chunk that has decoded once
/// costs no further allocation for the rest of the run.
#[derive(Debug)]
struct Chunk {
    /// The id of the chunk's first record.
    first: u32,
    /// The 46-byte header records, in id order.
    headers: Vec<u8>,
    /// The main lines of every game, back to back.
    moves: Vec<u16>,
    /// The key sequences, back to back.
    keys: Vec<u64>,
    /// The start FENs of the games that have one.
    fens: String,
    /// One row per record, in id order.
    rows: Vec<Row>,
    /// The error of each record that failed, in id order.
    errors: Vec<Error>,
    /// What the chunk's walk met.
    stats: ConvertStats,
    /// The walker's own buffers, reused game to game within the chunk.
    buf: GameBuf,
    /// Scratch for a record the memory map cannot serve.
    record: Vec<u8>,
}

impl Default for Chunk {
    fn default() -> Chunk {
        Chunk {
            first: 0,
            headers: Vec::new(),
            moves: Vec::new(),
            keys: Vec::new(),
            fens: String::new(),
            rows: Vec::new(),
            errors: Vec::new(),
            stats: ConvertStats::default(),
            buf: GameBuf::new(),
            record: Vec::new(),
        }
    }
}

impl Chunk {
    /// An empty chunk with its per-chunk buffers sized.
    fn new(batch: u32, keys: bool) -> Chunk {
        let mut chunk = Chunk {
            first: 0,
            headers: Vec::with_capacity(batch as usize * 46),
            moves: Vec::new(),
            keys: Vec::new(),
            fens: String::new(),
            rows: Vec::with_capacity(batch as usize),
            errors: Vec::new(),
            stats: ConvertStats::default(),
            buf: GameBuf::with_capacity(walk::DEFAULT_PLY_ROOM),
            record: Vec::new(),
        };
        chunk.buf.set_wants(keys, false);
        if keys {
            chunk.keys.reserve(batch as usize * 8);
            chunk.moves.reserve(batch as usize * 32);
        }
        chunk
    }

    /// Empties the chunk, keeping every arena's memory.
    fn reset(&mut self) {
        self.headers.clear();
        self.moves.clear();
        self.keys.clear();
        self.fens.clear();
        self.rows.clear();
        self.errors.clear();
        self.stats = ConvertStats::default();
        self.buf.clear();
    }

    /// Decodes every record of `first..=last` into the chunk's arenas, on a
    /// worker thread. Nothing is shared behind a lock: the chunk belongs to this
    /// call and the database is only read.
    fn decode(&mut self, db: &Database, first: u32, last: u32, want_annotations: bool) {
        self.reset();
        self.first = first;
        let moves = match db.moves() {
            Ok(moves) => moves,
            Err(e) => return self.fail_all(first, last, e),
        };
        for id in first..=last {
            self.stats.records += 1;
            // Every record gets its 46 bytes, whether it is a game or not, so
            // the writer stage can index row `i` at `headers[i * 46]`. A
            // record that never got as far as a header gets zeroes, which the
            // writer stage never reads: such a row is a reported failure.
            self.headers.resize(self.headers.len() + 46, 0);
            match self.one(db, moves, id, want_annotations) {
                Ok(row) => {
                    if row.err == NO_ERROR && row.game {
                        self.stats.games += 1;
                        self.stats.plies += row.moves.1 as u64;
                        self.stats.keys += row.keys.1 as u64;
                    }
                    self.rows.push(row);
                }
                Err(e) => {
                    let err = self.push_error(e);
                    self.rows.push(Row { err, ..Row::default() });
                    self.stats.failures += 1;
                }
            }
        }
    }

    /// Decodes one game into the arenas, or returns why it could not be.
    fn one(&mut self, db: &Database, moves: &DbFile, id: u32, want_annotations: bool) -> Result<Row> {
        let header = db.header_ref(id)?;
        if !matches!(header.kind(), RecordKind::Game) || header.is_deleted() {
            return Ok(Row::default());
        }
        let at = db.move_offset(&header)?;
        let record = move_record(moves, at, &mut self.record)?;
        let game = GameMoves::parse(&db.members().moves, record)?;
        self.buf.walk(id, at, &game)?;

        let mut row = Row { game: true, ..Row::default() };
        row.moves.0 = self.moves.len() as u32;
        self.moves.extend_from_slice(self.buf.moves());
        row.moves.1 = self.moves.len() as u32 - row.moves.0;

        row.keys.0 = self.keys.len() as u32;
        self.keys.extend_from_slice(self.buf.keys());
        row.keys.1 = self.keys.len() as u32 - row.keys.0;

        if let Some(fen) = self.buf.start_fen() {
            row.fen.0 = self.fens.len() as u32;
            self.fens.push_str(fen);
            row.fen.1 = self.fens.len() as u32 - row.fen.0;
        }
        row.start_chess960 = self.buf.start_chess960();
        row.annotated = want_annotations && db.annotation_offset(&header)? != 0;
        let slot = self.headers.len() - 46;
        if let Some(bytes) = self.headers.get_mut(slot..slot + 46) {
            bytes.copy_from_slice(header.bytes());
        }
        Ok(row)
    }

    /// Records an error against every record of the chunk, for a failure that
    /// is about the file rather than about one game.
    fn fail_all(&mut self, first: u32, last: u32, error: Error) {
        self.first = first;
        for _ in first..=last {
            self.stats.records += 1;
            self.stats.failures += 1;
            let err = self.push_error(error_clone(&error));
            self.rows.push(Row { err, ..Row::default() });
        }
    }

    /// Keeps an error and answers its index in [`Chunk::errors`].
    fn push_error(&mut self, error: Error) -> u32 {
        self.errors.push(error);
        (self.errors.len() - 1) as u32
    }
}

/// A copy of an error, for the one failure that is reported once per record.
///
/// Cloning a typed error is a path copy; it happens only when a whole chunk
/// failed, which on the reference database is never.
fn error_clone(error: &Error) -> Error {
    Error::corrupt(error.path().unwrap_or(std::path::Path::new("<database>")), 0, error.to_string())
}

/// Converts the database into `sink` across `threads` workers, delivering the
/// games in game-number order whatever the thread count.
///
/// The id space is cut into `batch`-record chunks ([`DEFAULT_BATCH`], 8,192),
/// every worker decodes a whole chunk into its own buffers, and one writer
/// stage — the calling thread — delivers the chunks in id order. The sink is
/// therefore called from one thread at a time, in exactly the sequence
/// [`for_each_game`] calls it in, with exactly the same payloads; the only
/// thing the thread count changes is how long it takes.
///
/// At most one wave of chunks is in flight, one per worker, and the next wave
/// is decoded while the current one is written. Peak memory is therefore a few
/// tens of MiB for a whole-database conversion at any thread count, and does
/// not grow with the size of the database.
///
/// `threads` of 0 or 1 runs [`for_each_game`] instead: there is nothing to
/// overlap, and the sequential path is the one whose order everything else is
/// compared against.
pub fn convert_parallel(db: &Database, sink: &mut impl GameSink, threads: usize, batch: u32) -> Result<ConvertStats> {
    if db.generation() == Generation::TwoCbh {
        return convert_parallel_v2(db, sink, threads, batch);
    }
    if threads <= 1 {
        return for_each_game(db, sink);
    }
    let batch = if batch == 0 { DEFAULT_BATCH } else { batch };
    let total = db.records();
    let ranges = ChunkRanges::new(total, batch);
    if ranges.is_empty() {
        return Ok(ConvertStats { complete: true, ..ConvertStats::default() });
    }
    if ranges.len() == 1 {
        return for_each_game(db, sink);
    }

    let keys = sink.wants_keys();
    let want_annotations = sink.wants_annotations();
    let workers = threads.min(ranges.len());
    let capacity = workers.saturating_mul(2).min(ranges.len()).max(1);

    // A claimed chunk remains in flight through synchronous delivery. The
    // free-list is the admission bound: never allocate a replacement arena
    // because a writer has removed (but not yet returned) a completed chunk.
    // Claimed indices are consecutive, and delivered strictly in order,
    // so at most capacity live indices occupy a collision-free ring.
    struct ReorderState {
        ready: Vec<Option<Chunk>>,
        free: Vec<Chunk>,
        next: usize,
        cancelled: bool,
    }

    struct ReorderBuffer {
        state: std::sync::Mutex<ReorderState>,
        chunk_ready: std::sync::Condvar,
        slot_available: std::sync::Condvar,
    }

    let reorder = ReorderBuffer {
        state: std::sync::Mutex::new(ReorderState {
            ready: std::iter::repeat_with(|| None).take(capacity).collect(),
            free: (0..capacity).map(|_| Chunk::new(batch, keys)).collect(),
            next: 0,
            cancelled: false,
        }),
        chunk_ready: std::sync::Condvar::new(),
        slot_available: std::sync::Condvar::new(),
    };

    let mut writer = Writer {
        db,
        buf: GameBuf::with_capacity(walk::DEFAULT_PLY_ROOM),
        scratch: Vec::new(),
        stats: ConvertStats { complete: true, ..ConvertStats::default() },
    };

    let pool_threads = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .map_err(|e| Error::corrupt(db.base(), 0, format!("thread pool creation failed: {e}")))?;

    let mut deliver_err: Option<Error> = None;

    pool_threads.in_place_scope(|s| {
        for _ in 0..workers {
            s.spawn(|_| {
                loop {
                    let mut state = reorder.state.lock().unwrap();
                    while state.free.is_empty() && state.next < ranges.len() && !state.cancelled {
                        state = reorder.slot_available.wait(state).unwrap();
                    }
                    if state.cancelled || state.next >= ranges.len() {
                        break;
                    }
                    let chunk_idx = state.next;
                    state.next += 1;
                    let mut chunk = state.free.pop().expect("available chunk");
                    drop(state);

                    let (first, last) = ranges.at(chunk_idx);
                    let decoded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        chunk.decode(db, first, last, want_annotations);
                    }));
                    let mut state = reorder.state.lock().unwrap();
                    if let Err(panic) = decoded {
                        state.cancelled = true;
                        reorder.chunk_ready.notify_all();
                        reorder.slot_available.notify_all();
                        drop(state);
                        std::panic::resume_unwind(panic);
                    }
                    if state.cancelled {
                        break;
                    }
                    let slot = &mut state.ready[chunk_idx % capacity];
                    assert!(slot.is_none(), "live chunk ring collision");
                    *slot = Some(chunk);
                    reorder.chunk_ready.notify_one();
                }
            });
        }

        // A sink panic must wake every worker waiting for a returned arena
        // before the scope joins its children. Cancellation is changed under
        // the same mutex used for the condition waits (no lost wake).
        let delivered = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for chunk_idx in 0..ranges.len() {
                if sink.cancelled() {
                    writer.stats.complete = false;
                    break;
                }

                let mut state = reorder.state.lock().unwrap();
                let slot = chunk_idx % capacity;
                while state.ready[slot].is_none() && !state.cancelled {
                    state = reorder.chunk_ready.wait(state).unwrap();
                }
                if state.cancelled {
                    writer.stats.complete = false;
                    break;
                }
                let chunk = state.ready[slot].take().expect("ready chunk");
                drop(state);

                if let Err(e) = writer.deliver(sink, &chunk, want_annotations) {
                    deliver_err = Some(e);
                    break;
                }
                let mut state = reorder.state.lock().unwrap();
                state.free.push(chunk);
                reorder.slot_available.notify_one();
            }
        }));
        let mut state = reorder.state.lock().unwrap();
        state.cancelled = true;
        reorder.slot_available.notify_all();
        reorder.chunk_ready.notify_all();
        drop(state);
        if let Err(panic) = delivered {
            std::panic::resume_unwind(panic);
        }
    });

    if let Some(e) = deliver_err {
        return Err(e);
    }

    Ok(writer.stats)
}

/// A compact schedule: derive bounds only for admitted ordinals. No
/// allocation proportional to record count, even for batch=1 or early stop.
#[derive(Clone, Copy)]
struct ChunkRanges {
    total: u32,
    batch: u32,
    len: usize,
}
impl ChunkRanges {
    fn new(total: u32, batch: u32) -> Self {
        assert!(batch != 0);
        Self { total, batch, len: total.div_ceil(batch) as usize }
    }
    fn len(self) -> usize {
        self.len
    }
    fn is_empty(self) -> bool {
        self.len == 0
    }
    fn at(self, ordinal: usize) -> (u32, u32) {
        assert!(ordinal < self.len);
        // The ordinal is bounded by ceil(total/batch), so the widened
        // product and inclusive end cannot overflow even at u32::MAX.
        let first = ordinal as u64 * u64::from(self.batch) + 1;
        let last = (first + u64::from(self.batch) - 1).min(u64::from(self.total));
        (u32::try_from(first).expect("validated chunk start"), u32::try_from(last).expect("bounded chunk end"))
    }
}

/// The writer stage: one thread, in id order, resolving names as it goes.
///
/// The names are resolved here rather than in the workers, because the writer
/// owns the name buffers and can therefore reuse them for every game of every
/// chunk: the workers hand over `moves2`, the keys and the start position, and
/// the name lookups — two random reads into the mapped `.cbp` each — happen
/// once, in one place, with one set of buffers.
struct Writer<'db> {
    db: &'db Database,
    buf: GameBuf,
    /// Scratch for an annotation record, when the map cannot serve it.
    scratch: Vec<u8>,
    stats: ConvertStats,
}

impl Writer<'_> {
    /// Hands every record of one chunk to the sink, in id order.
    fn deliver(&mut self, sink: &mut impl GameSink, chunk: &Chunk, want_annotations: bool) -> Result<()> {
        for (index, row) in chunk.rows.iter().enumerate() {
            let id = chunk.first + index as u32;
            self.stats.records += 1;
            if row.err != NO_ERROR {
                let error = &chunk.errors[row.err as usize];
                sink.failed(id, error);
                self.stats.failures += 1;
                continue;
            }
            if !row.game {
                self.stats.skipped += 1;
                continue;
            }
            let Some(header) = header_of(chunk, index) else {
                sink.failed(id, &Error::corrupt(self.db.base(), 0, "the chunk has no header for the record"));
                self.stats.failures += 1;
                continue;
            };
            let header_ref = GameHeaderRef::from(header);
            walk::resolve_names(&header, self.db.require_classic_entities()?, &mut self.buf)?;
            let annotations = if row.annotated && want_annotations {
                match annotations_of(self.db, &header, &mut self.scratch) {
                    Ok(a) => a,
                    Err(e) => {
                        sink.failed(id, &e);
                        self.stats.failures += 1;
                        continue;
                    }
                }
            } else {
                None
            };
            let moves = span(&chunk.moves, row.moves);
            let keys = span(&chunk.keys, row.keys);
            let fen = span_str(&chunk.fens, row.fen);
            let game = game_ref(id, header_ref, self.buf.names(), fen, row.start_chess960, moves, keys, annotations);
            sink.game(game);
            self.stats.games += 1;
            self.stats.plies += moves.len() as u64;
            self.stats.keys += keys.len() as u64;
        }
        Ok(())
    }
}

/// The `id`th header record of a chunk, borrowed from its copy of the bytes.
fn header_of(chunk: &Chunk, index: usize) -> Option<cbvault_format::cbh::GameHeaderRef<'_>> {
    let at = index * 46;
    let bytes: &[u8; 46] = chunk.headers.get(at..at + 46)?.try_into().ok()?;
    Some(cbvault_format::cbh::GameHeaderRef::from_bytes(chunk.first + index as u32, bytes))
}

/// The part of `haystack` a row's `(offset, length)` names.
fn span<T>(haystack: &[T], (at, len): (u32, u32)) -> &[T] {
    let at = at as usize;
    let end = at.saturating_add(len as usize);
    haystack.get(at..end).unwrap_or(&[])
}

/// The text a row's `(offset, length)` names, or `None` when it is empty.
fn span_str(text: &str, span: (u32, u32)) -> Option<&str> {
    let at = span.0 as usize;
    let end = at.saturating_add(span.1 as usize);
    (span.1 != 0).then(|| &text[at..end])
}

#[cfg(test)]
mod schedule_tests {
    use super::*;
    #[test]
    fn ordinal_schedule_matches_eager_ranges_and_handles_maximum_id() {
        for total in 0..=257 {
            for batch in 1..=32 {
                let schedule = ChunkRanges::new(total, batch);
                let expected: Vec<_> =
                    (1..=total).step_by(batch as usize).map(|first| (first, total.min(first + batch - 1))).collect();
                assert_eq!((0..schedule.len()).map(|i| schedule.at(i)).collect::<Vec<_>>(), expected);
            }
        }
        for batch in [1, 2, 8192, u32::MAX] {
            let schedule = ChunkRanges::new(u32::MAX, batch);
            assert_eq!(schedule.at(0), (1, batch));
            assert_eq!(schedule.at(schedule.len() - 1).1, u32::MAX);
            if schedule.len() > 1 {
                assert_eq!(schedule.at(schedule.len() - 2).1 + 1, schedule.at(schedule.len() - 1).0);
            }
        }
        assert!(std::mem::size_of::<ChunkRanges>() <= 2 * std::mem::size_of::<usize>() + 8);
    }
}
