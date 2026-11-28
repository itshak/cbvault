//! The namebases as the conversion and search paths need them: entity names by
//! id, borrowed from the mapped file, and name to id by binary search of the
//! sorted tree every namebase's records form.
//!
//! Borrowed access uses mapped bytes. Callback access and sorted-key
//! lookup also work with bounded positioned reads. Higher-level entity
//! names retain owned bytes only where their lifetime requires it.
//!
//! Classic tree links are not a reliable search index: real tournament
//! namebases contain ordering violations that hide valid records. Reverse
//! lookup scans physical records once, skips deleted/blank records and builds
//! a compact sorted UTF-8 key index. Native lookup uses the same index type.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use cbvault_format::cbh::Entity;
use cbvault_format::cbh::bytes::NameBuf;
use cbvault_format::error::{Error, Result};
use cbvault_format::file::DbFile;

/// The fixed value at 0x08 of every namebase header.
const MAGIC: i32 = 1_234_567_890;
/// The header before the first record, plus whatever extra bytes a file has.
const HEADER: u64 = 28;
/// The largest record data accepted; the real ones are at most 1,608 bytes.
const MAX_DATA: i32 = 64 << 10;
/// The left child of a deleted record.
const DELETED: i32 = -999;
/// A record's own head: two child indexes and one byte this crate skips.
const NODE_HEAD: usize = 9;

/// Compact sorted UTF-8 index shared by classic and native entity readers.
#[derive(Clone, Copy, Debug)]
struct KeyEntry<I> {
    offset: u32,
    id: I,
}

#[derive(Debug)]
pub(super) struct KeyTable<I> {
    keys: Vec<u8>,
    index: Vec<KeyEntry<I>>,
}

#[inline]
fn get_key(keys: &[u8], offset: u32) -> &[u8] {
    let o = offset as usize;
    let len = u32::from_le_bytes(keys[o..o + 4].try_into().unwrap()) as usize;
    &keys[o + 4..o + 4 + len]
}

impl<I: Copy + Ord + Send + Sync> KeyTable<I> {
    pub(super) fn new() -> Self {
        Self { keys: Vec::new(), index: Vec::new() }
    }

    pub(super) fn add(&mut self, id: I, key: &str, path: &Path) -> Result<()> {
        if key.is_empty() {
            return Ok(());
        }
        let offset = u32::try_from(self.keys.len())
            .map_err(|_| Error::corrupt(path, 0, "entity key arena exceeds u32 offsets"))?;
        let len = u32::try_from(key.len()).map_err(|_| Error::corrupt(path, 0, "entity key exceeds u32 length"))?;
        self.keys.try_reserve(4 + key.len()).map_err(|_| Error::corrupt(path, 0, "entity key allocation failed"))?;
        self.index.try_reserve(1).map_err(|_| Error::corrupt(path, 0, "entity index allocation failed"))?;
        self.keys.extend_from_slice(&len.to_le_bytes());
        self.keys.extend_from_slice(key.as_bytes());
        self.index.push(KeyEntry { offset, id });
        Ok(())
    }

    pub(super) fn sort(&mut self) {
        use rayon::prelude::*;
        self.index.par_sort_unstable_by(|a, b| {
            get_key(&self.keys, a.offset).cmp(get_key(&self.keys, b.offset)).then_with(|| a.id.cmp(&b.id))
        });
    }

    pub(super) fn find_all(&self, want: &[u8]) -> Vec<I> {
        if want.is_empty() {
            return Vec::new();
        }
        let start = self.index.partition_point(|e| get_key(&self.keys, e.offset) < want);
        let end = self.index[start..].partition_point(|e| get_key(&self.keys, e.offset) == want) + start;
        self.index[start..end].iter().map(|e| e.id).collect()
    }

    pub(super) fn find_prefix(&self, prefix: &[u8]) -> Vec<I> {
        if prefix.is_empty() {
            return Vec::new();
        }
        let start = self.index.partition_point(|e| get_key(&self.keys, e.offset) < prefix);
        let end = self.index[start..].partition_point(|e| get_key(&self.keys, e.offset).starts_with(prefix)) + start;
        self.index[start..end].iter().map(|e| e.id).collect()
    }
}

/// One record of a namebase as the search path reads it.
struct Node<'a> {
    /// The record's data, after its nine-byte tree head.
    data: &'a [u8],
}

/// Which namebase a file is, and so which fields its records hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// `.cbp`: a last name then a forename.
    Player,
    /// `.cbt`: a title then a place.
    Tournament,
    /// `.cbc`: one name.
    Annotator,
    /// `.cbs`: one name.
    Source,
    /// `.cbe`: one name.
    Team,
}

impl Kind {
    /// The extension the file is written with.
    const fn ext(self) -> &'static str {
        match self {
            Kind::Player => ".cbp",
            Kind::Tournament => ".cbt",
            Kind::Annotator => ".cbc",
            Kind::Source => ".cbs",
            Kind::Team => ".cbe",
        }
    }

    /// The narrowest record data the file may hold.
    const fn min_data(self) -> i32 {
        match self {
            Kind::Player => 50,
            Kind::Tournament => 0x4a,
            Kind::Annotator => 45,
            Kind::Source => 25,
            Kind::Team => 50,
        }
    }

    /// The width of the field the tree is sorted by, and the whole name of a
    /// single-field record.
    const fn name_width(self) -> usize {
        match self {
            Kind::Player => 30,
            Kind::Tournament => 40,
            Kind::Annotator => 45,
            Kind::Source => 25,
            Kind::Team => 50,
        }
    }

    /// The width of the field after the first: the player's forename, the
    /// tournament's place. 0 for a record that holds one name.
    const fn second_width(self) -> usize {
        match self {
            Kind::Player => 20,
            Kind::Tournament => 30,
            _ => 0,
        }
    }
}

/// One namebase file: a header, then fixed-size records, each placed in a
/// sorted tree by its first name field.
struct Namebase {
    file: DbFile,
    /// The offset of the first record.
    header: u64,
    /// One record's size, tree head included.
    record: u64,
    /// Records in the file, deleted ones included.
    count: u32,
    /// Which file this is, and so which fields its records hold.
    kind: Kind,
    /// Sorted (key, id) table built lazily on first lookup.
    table: OnceLock<KeyTable<u32>>,
    table_build: std::sync::Mutex<()>,
}

impl Namebase {
    /// Opens `path`, whose records must carry at least the fields `kind` needs.
    fn open(path: PathBuf, kind: Kind, mode: cbvault_format::file::ReadMode) -> Result<Self> {
        let file = DbFile::open_with_mode(path.clone(), mode)?;
        let len = file.size()?;
        if len < HEADER {
            return Err(Error::corrupt(&path, 0, format!("{len}-byte file is shorter than its header")));
        }
        let head = file.read(0, HEADER as usize)?;
        let int = |o: usize| i32::from_le_bytes(head[o..o + 4].try_into().unwrap_or_default());
        if int(0x08) != MAGIC {
            return Err(Error::corrupt(&path, 0x08, "bad magic"));
        }
        let data = int(0x0c);
        if !(kind.min_data()..=MAX_DATA).contains(&data) {
            return Err(Error::corrupt(&path, 0x0c, format!("record data size {data}")));
        }
        let extra = int(0x18);
        if extra != 0 && extra != 4 {
            return Err(Error::corrupt(&path, 0x18, format!("{extra} extra header bytes")));
        }
        let header = HEADER + extra as u64;
        let record = NODE_HEAD as u64 + data as u64;
        Ok(Namebase {
            file,
            header,
            record,
            count: u32::try_from(len.saturating_sub(header) / record).unwrap_or(u32::MAX),
            kind,
            table: OnceLock::new(),
            table_build: std::sync::Mutex::new(()),
        })
    }

    /// Records in the file, deleted ones included.
    fn count(&self) -> u32 {
        self.count
    }

    /// The record `id` as the search path reads it, or `None` for an id past
    /// the file and a deleted record.
    fn node(&self, id: i32) -> Result<Option<Node<'_>>> {
        if id < 0 || u64::from(id as u32) >= u64::from(self.count) {
            return Ok(None);
        }
        let at = self.header + u64::from(id as u32) * self.record;
        let Some(slice) = self.file.slice_at(at, self.record as usize) else {
            return Err(Error::corrupt(
                self.file.path(),
                at,
                "an entity name is borrowed from the memory map; build with the `mmap` feature",
            ));
        };
        Ok(node_of(slice))
    }

    /// The name of record `id`, or `None` for an id past the file, a deleted
    /// record and a blank one.
    fn name(&self, id: u32) -> Result<Option<Name<'_>>> {
        let Some(node) = self.node(id as i32)? else { return Ok(None) };
        let last = self.key(&node);
        if last.is_empty() {
            return Ok(None);
        }
        Ok(Some(Name { last, first: self.second(&node) }))
    }

    /// The sorted name field of a record, up to its first zero byte.
    fn key<'a>(&self, node: &Node<'a>) -> &'a [u8] {
        field(node.data, 0, self.kind.name_width())
    }

    /// The second name field — the player's forename, the tournament's place —
    /// or an empty slice for a single-field record.
    fn second<'a>(&self, node: &Node<'a>) -> &'a [u8] {
        let width = self.kind.second_width();
        if width == 0 {
            return &[];
        }
        field(node.data, self.kind.name_width(), width)
    }

    /// Returns the sorted key table, building it on first lookup.
    fn table(&self) -> Result<&KeyTable<u32>> {
        if let Some(t) = self.table.get() {
            return Ok(t);
        }
        let _guard = self.table_build.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = self.table.get() {
            return Ok(t);
        }
        let built = self.build_table()?;
        let _ = self.table.set(built);
        Ok(self.table.get().expect("just set"))
    }

    /// Visit full record windows in order, borrowing mapped bytes or reusing
    /// a bounded scratch buffer for positioned files.
    fn visit_records(&self, mut add: impl FnMut(u32, &[u8]) -> Result<()>) -> Result<()> {
        let rec_size = self.record as usize;
        let per_batch = (64 * 1024 / rec_size).max(1) as u32;
        let mut scratch = Vec::new();
        let mut first = 0;
        while first < self.count {
            let count = (self.count - first).min(per_batch);
            let at = self.header + u64::from(first) * self.record;
            let len = count as usize * rec_size;
            let bytes = if let Some(bytes) = self.file.slice_at(at, len) {
                bytes
            } else {
                scratch.resize(len, 0);
                self.file.read_into(at, &mut scratch)?;
                &scratch
            };
            for (i, slice) in bytes.chunks_exact(rec_size).enumerate() {
                add(first + i as u32, slice)?;
            }
            first += count;
        }

        Ok(())
    }

    /// Builds the sorted key table in bounded record windows in either I/O mode.
    fn build_table(&self) -> Result<KeyTable<u32>> {
        let mut table = KeyTable::new();
        let mut decoded = NameBuf::new();
        self.visit_records(|id, slice| {
            let Some(node) = node_of(slice) else { return Ok(()) };
            let raw = self.key(&node);
            if let Ok(key) = std::str::from_utf8(raw) {
                table.add(id, key, self.file.path())
            } else {
                decoded.set(raw);
                table.add(id, decoded.as_str(), self.file.path())
            }
        })?;
        table.sort();
        Ok(table)
    }

    /// Every id whose sorted name field is `name`, in ascending id order.
    ///
    /// Built on first lookup via [`KeyTable`] in O(log N) binary search.
    fn find_all(&self, name: &str) -> Result<Vec<u32>> {
        if name.is_empty() {
            return Ok(Vec::new());
        }
        let table = self.table()?;
        Ok(table.find_all(name.as_bytes()))
    }

    /// Every id whose sorted name field begins with `prefix`.
    fn find_prefix(&self, prefix: &str) -> Result<Vec<u32>> {
        if prefix.is_empty() {
            return Ok(Vec::new());
        }
        let table = self.table()?;
        Ok(table.find_prefix(prefix.as_bytes()))
    }

    #[cfg(test)]
    pub(crate) fn scan_all(&self, name: &str) -> Result<Vec<u32>> {
        let want = name.as_bytes();
        let mut ids = Vec::new();
        for id in 0..self.count {
            let Some(node) = self.node(id as i32)? else { continue };
            if self.key(&node) == want {
                ids.push(id);
            }
        }
        Ok(ids)
    }
}

/// A record's tree head and data, given its bytes; a deleted record is `None`.
fn node_of(bytes: &[u8]) -> Option<Node<'_>> {
    if bytes.len() < NODE_HEAD {
        return None;
    }
    let int = |o: usize| i32::from_le_bytes(bytes[o..o + 4].try_into().unwrap_or_default());
    let left = int(0);
    if left == DELETED {
        return None;
    }
    Some(Node { data: &bytes[NODE_HEAD..] })
}

/// The name field at `at`, cut at its width and at its first zero byte.
fn field(data: &[u8], at: usize, width: usize) -> &[u8] {
    if at >= data.len() {
        return &[];
    }
    let end = at.saturating_add(width).min(data.len());
    let field = &data[at..end];
    let stop = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    &field[..stop]
}

/// One entity's name, borrowed from the mapped namebase as one or two slices.
///
/// The format stores a player's last name and forename in one record, and a
/// tournament's title and place in another, so a name is one or two borrowed
/// field slices: nothing is copied to hand one out and nothing is allocated to
/// hold one. The bytes are the database's own code page — UTF-8 where a field
/// holds it, Windows-1252 above — so [`Name::as_str`] answers for the names
/// that already are UTF-8 (all but 356 of the reference database's 463,262
/// players) and [`Name::push_text`] decodes the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Name<'a> {
    /// The first field: a last name, a title, or the whole name.
    last: &'a [u8],
    /// The second field: a forename, a place, or empty.
    first: &'a [u8],
}

impl<'a> Name<'a> {
    /// The empty name, for an entity the database does not have: a caller then
    /// never has to decide what a missing name means.
    pub const fn blank() -> Name<'a> {
        Name { last: &[], first: &[] }
    }

    /// A name of one field, for a record that holds one.
    pub const fn of(last: &'a [u8]) -> Name<'a> {
        Name { last, first: &[] }
    }

    /// A name of two fields: a player's last name and forename, or a
    /// tournament's title and place.
    pub const fn pair(last: &'a [u8], first: &'a [u8]) -> Name<'a> {
        Name { last, first }
    }

    /// The first field's bytes, as stored.
    #[inline]
    pub fn last(&self) -> &'a [u8] {
        self.last
    }

    /// The second field's bytes, as stored; empty for a single-field name.
    #[inline]
    pub fn first(&self) -> &'a [u8] {
        self.first
    }

    /// Whether the name is blank.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.last.is_empty() && self.first.is_empty()
    }

    /// The name as UTF-8 when its bytes already are: the whole name for a
    /// single-field record, and `None` for a two-field one, whose name is the
    /// two fields joined.
    #[inline]
    pub fn as_str(&self) -> Option<&'a str> {
        if !self.first.is_empty() {
            return None;
        }
        std::str::from_utf8(self.last).ok()
    }

    /// The first field decoded into `buf`, whose borrow the result keeps.
    #[inline]
    pub fn decode_last<'b>(&self, buf: &'b mut NameBuf) -> &'b str {
        buf.set(self.last);
        buf.as_str()
    }

    /// The second field decoded into `buf`, whose borrow the result keeps; the
    /// empty string for a single-field record.
    #[inline]
    pub fn decode_first<'b>(&self, buf: &'b mut NameBuf) -> &'b str {
        if self.first.is_empty() {
            return "";
        }
        buf.set(self.first);
        buf.as_str()
    }

    /// The whole name appended to `out`: `Last, First` for a player, the title
    /// for everything else, decoded by the rules the PGN tags use.
    pub fn push_text(&self, out: &mut String) {
        let mut buf = NameBuf::new();
        if self.first.is_empty() {
            out.push_str(self.decode_last(&mut buf));
            return;
        }
        if !self.last.is_empty() {
            out.push_str(self.decode_last(&mut buf));
            out.push_str(", ");
        }
        out.push_str(self.decode_first(&mut buf));
    }
}

/// The namebases of a classic database: the four the format requires, and
/// `.cbe` teams when the set has the file.
///
/// This is the bridge's own reader of the namebases (see the module docs). It
/// answers both directions a consumer needs from the same mapped bytes — id to
/// name for the conversion and the export, name to id for the search — and
/// holds no copy of any of them.
pub struct Entities {
    players: Namebase,
    tournaments: Namebase,
    annotators: Namebase,
    sources: Namebase,
    teams: Option<Namebase>,
}

impl std::fmt::Debug for Entities {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entities")
            .field("players", &self.players.count())
            .field("tournaments", &self.tournaments.count())
            .field("annotators", &self.annotators.count())
            .field("sources", &self.sources.count())
            .field("teams", &self.teams.as_ref().map(Namebase::count))
            .finish()
    }
}

impl Entities {
    /// Opens the namebases that share `stem`'s path — the extension appended,
    /// resolved case-insensitively. The four the format requires must be
    /// there; `.cbe` is optional.
    pub fn open(stem: &Path) -> Result<Self> {
        Self::open_with_mode(stem, cbvault_format::file::ReadMode::from_environment())
    }

    /// Open all namebases with explicit I/O policy.
    pub fn open_with_mode(stem: &Path, mode: cbvault_format::file::ReadMode) -> Result<Self> {
        let file = |kind: Kind| Namebase::open(super::sibling(stem, kind.ext()), kind, mode);
        let teams = match file(Kind::Team) {
            Ok(teams) => Some(teams),
            Err(Error::Io { .. }) => None,
            Err(e) => return Err(e),
        };
        Ok(Entities {
            players: file(Kind::Player)?,
            tournaments: file(Kind::Tournament)?,
            annotators: file(Kind::Annotator)?,
            sources: file(Kind::Source)?,
            teams,
        })
    }

    /// Records in each of the four namebases, deleted ones included: players,
    /// tournaments, annotators, sources.
    pub fn counts(&self) -> [u64; 4] {
        [
            u64::from(self.players.count()),
            u64::from(self.tournaments.count()),
            u64::from(self.annotators.count()),
            u64::from(self.sources.count()),
        ]
    }

    /// Records in `.cbe` (teams), 0 when the set has no such file.
    pub fn team_count(&self) -> u64 {
        self.teams.as_ref().map_or(0, |teams| u64::from(teams.count()))
    }

    /// The namebase that holds `entity`, or `None` for teams in a set that has
    /// no `.cbe`.
    fn of(&self, entity: Entity) -> Option<&Namebase> {
        Some(match entity {
            Entity::Player => &self.players,
            Entity::Tournament => &self.tournaments,
            Entity::Annotator => &self.annotators,
            Entity::Source => &self.sources,
            Entity::Team => self.teams.as_ref()?,
        })
    }

    /// The name of entity `id` of `entity`'s namebase, or `None` for an id past
    /// the file, a deleted record and a blank one. The bytes are borrowed from
    /// the mapped file: nothing is allocated to look a name up.
    pub fn name(&self, entity: Entity, id: u32) -> Result<Option<Name<'_>>> {
        match self.of(entity) {
            Some(file) => file.name(id),
            None => Ok(None),
        }
    }

    /// Whether the namebase is memory mapped. Absent optional namebases
    /// behave like mapped empty sources.
    pub(crate) fn name_is_mapped(&self, entity: Entity) -> bool {
        self.of(entity).is_none_or(|file| file.file.as_slice().is_some())
    }

    /// Visit a classic name for the duration of a callback, using a bounded
    /// stack record for positioned reads when memory mapping is disabled.
    pub fn with_name<T>(&self, entity: Entity, id: u32, f: impl FnOnce(Option<Name<'_>>) -> T) -> Result<T> {
        let Some(file) = self.of(entity) else {
            return Ok(f(None));
        };
        if id >= file.count || id > i32::MAX as u32 {
            return Ok(f(None));
        }
        let at = file.header + u64::from(id) * file.record;
        let mut scratch = [0u8; NODE_HEAD + 70];
        let bytes = if let Some(bytes) = file.file.slice_at(at, file.record as usize) {
            bytes
        } else {
            let bytes = &mut scratch[..NODE_HEAD + file.kind.name_width() + file.kind.second_width()];
            file.file.read_into(at, bytes)?;
            bytes
        };
        let name = node_of(bytes).and_then(|node| {
            let last = file.key(&node);
            (!last.is_empty()).then(|| Name { last, first: file.second(&node) })
        });
        Ok(f(name))
    }

    /// Every id of `entity`'s namebase with its name, in ascending id order —
    /// the bulk export a consumer interns its player, event, site, annotator
    /// and source tables from. A deleted or blank record is skipped.
    pub fn for_each(&self, entity: Entity, mut f: impl FnMut(u32, Name<'_>)) -> Result<()> {
        let Some(file) = self.of(entity) else { return Ok(()) };
        file.visit_records(|id, bytes| {
            if let Some(node) = node_of(bytes) {
                let last = file.key(&node);
                if !last.is_empty() {
                    f(id, Name::pair(last, file.second(&node)));
                }
            }
            Ok(())
        })
    }

    /// Find all decoded first-field matches (surname/title), exact or prefix.
    pub(super) fn lookup(&self, entity: Entity, query: &str, prefix: bool) -> Result<Vec<u32>> {
        let Some(file) = self.of(entity) else { return Ok(Vec::new()) };
        if prefix { file.find_prefix(query) } else { file.find_all(query) }
    }

    #[cfg(test)]
    pub(crate) fn scan_all_players(&self, name: &str) -> Result<Vec<u32>> {
        self.players.scan_all(name)
    }

    /// The name of the player `id` written into `buf` as `Last, First`, so a
    /// lookup can be checked against what the database holds. `false` for an id
    /// the file does not have.
    pub fn player_text(&self, id: u32, buf: &mut String) -> Result<bool> {
        self.entity_text(Entity::Player, id, buf)
    }

    /// The name of the entity `id` written into `buf`, the way the PGN tags
    /// spell it: `Last, First` for a player, `title, place` for a tournament,
    /// and the name alone for an annotator, a source and a team.
    pub fn entity_text(&self, entity: Entity, id: u32, buf: &mut String) -> Result<bool> {
        self.with_name(entity, id, |name| {
            let Some(name) = name else {
                return false;
            };
            name.push_text(buf);
            true
        })
    }
}
