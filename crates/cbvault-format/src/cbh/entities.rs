// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! `.cbp` `.cbt` `.cbc` `.cbs` (and `.cbe`): players, tournaments, annotators,
//! sources and teams.
//!
//! Each file is a small little-endian header and fixed-size records; an entity
//! id is a record's 0-based position. The records also form a sorted tree,
//! which a reader addressing entities by id does not need. Text is a
//! single-byte code page, read as UTF-8 where it is valid UTF-8 (see
//! the private `super::bytes::text` helper).
//!
//! Ported from `cbformat`'s `cbh/entities.rs` (MIT, `oschess-cb-bridge` @
//! `ca9e8f8e`); modified by cbvault: sibling files are resolved
//! case-insensitively, and `.cbe` (teams) is read beside the four id-referenced
//! namebases. See `docs/provenance.md`.

use std::path::{Path, PathBuf};

use super::bytes::{NameBuf, le_i32, text_with_codepage};
use crate::codepage::CodePage;
use crate::error::{Error, Result};
use crate::file::DbFile;
use crate::game::{Date, Player, Source, Team, Tournament, format_team_name};

/// The fixed value at 0x08 of every entity file header.
const MAGIC: i32 = 1_234_567_890;
/// Largest record data accepted; the real ones are at most 1,608 bytes.
const MAX_DATA: i32 = 64 << 10;
/// The left child of a deleted record.
const DELETED: i32 = -999;

/// An entity record's data, borrowed from the mapped file where there is one.
#[derive(Debug)]
enum Data<'a> {
    /// Borrowed from the memory map: no allocation.
    Mapped(&'a [u8]),
    /// Read into a buffer, for a database opened without mapping.
    Owned(Vec<u8>),
}

impl Data<'_> {
    /// The record's data slice.
    #[inline]
    fn as_slice(&self) -> &[u8] {
        match self {
            Data::Mapped(b) => b,
            Data::Owned(v) => v.as_slice(),
        }
    }
}

impl std::ops::Deref for Data<'_> {
    type Target = [u8];
    #[inline]
    fn deref(&self) -> &[u8] {
        self.as_slice()
    }
}

/// One entity file: a header, then fixed-size records.
#[derive(Debug)]
struct EntityFile {
    file: DbFile,
    header: u64,
    record: u64,
    count: u64,
}

impl EntityFile {
    /// Opens `path`, whose records must carry at least `min_data` bytes of data.
    fn open(path: PathBuf, min_data: usize, mode: crate::file::ReadMode) -> Result<Self> {
        Self::from_file(DbFile::open_with_mode(path, mode)?, min_data)
    }

    fn from_file(file: DbFile, min_data: usize) -> Result<Self> {
        let bad = |what: String| Error::corrupt(file.path(), 0, what);
        let len = file.len()?;
        if len < 28 {
            return Err(bad(format!("{len}-byte file is shorter than its header")));
        }
        let h = file.read(0, 28)?;
        if le_i32(&h, 0x08) != MAGIC {
            return Err(bad("bad magic".into()));
        }
        let data = le_i32(&h, 0x0c);
        if !(min_data as i32..=MAX_DATA).contains(&data) {
            return Err(bad(format!("record data size {data}")));
        }
        let extra = le_i32(&h, 0x18);
        if extra != 0 && extra != 4 {
            return Err(bad(format!("{extra} extra header bytes")));
        }
        let header = 28 + extra as u64;
        let record = 9 + data as u64;
        let count = len.saturating_sub(header) / record;
        Ok(EntityFile { file, header, record, count })
    }

    // Read only the fixed prefix needed by metadata decoders, rather than
    // allocating/copying a complete entity record in positioned mode.
    fn with_prefix<T>(&self, id: u32, n: usize, callback: impl FnOnce(Option<&[u8]>) -> T) -> Result<T> {
        if u64::from(id) >= self.count {
            return Ok(callback(None));
        }
        let at = self.header + u64::from(id) * self.record;
        let len = 9 + n;
        if len > self.record as usize || len > 128 {
            return Err(Error::corrupt(self.file.path(), at, "invalid entity prefix"));
        }
        let mut scratch = [0u8; 128];
        let bytes = if let Some(b) = self.file.slice_at(at, len) {
            b
        } else {
            let b = &mut scratch[..len];
            self.file.read_into(at, b)?;
            b
        };
        Ok(callback(if le_i32(bytes, 0) == DELETED { None } else { Some(&bytes[9..]) }))
    }

    fn with_clamped_prefix<T>(&self, id: u32, max_n: usize, callback: impl FnOnce(Option<&[u8]>) -> T) -> Result<T> {
        let data_cap = (self.record as usize).saturating_sub(9);
        self.with_prefix(id, max_n.min(data_cap), callback)
    }

    fn visit(&self, cancelled: impl Fn() -> bool, mut each: impl FnMut(u32, &[u8]) -> Result<()>) -> Result<bool> {
        let stride = self.record as usize;
        let per_batch = (64 * 1024 / stride).max(1) as u64;
        let mut scratch = Vec::new();
        let mut first = 0;
        let end = self.count.min(u64::from(u32::MAX) + 1);
        while first < end {
            if cancelled() {
                return Ok(false);
            }
            let n = (end - first).min(per_batch);
            let at = self.header + first * self.record;
            let len = n as usize * stride;
            let bytes = if let Some(b) = self.file.slice_at(at, len) {
                b
            } else {
                scratch.resize(len, 0);
                self.file.read_into(at, &mut scratch)?;
                &scratch
            };
            for (i, record) in bytes.chunks_exact(stride).enumerate() {
                if i.is_multiple_of(256) && cancelled() {
                    return Ok(false);
                }
                if le_i32(record, 0) != DELETED {
                    each((first + i as u64) as u32, &record[9..])?;
                }
            }
            first += n;
        }
        Ok(!cancelled())
    }

    /// Records in the file, deleted ones included.
    fn count(&self) -> u64 {
        self.count
    }

    /// The data of entity `id`, or `None` for an id past the file or a
    /// deleted record.
    fn data(&self, id: u32) -> Result<Option<Vec<u8>>> {
        Ok(self.data_ref(id)?.map(|d| d.to_vec()))
    }

    /// The data of entity `id` borrowed from the memory map where the file is
    /// mapped — the common case, and the one the export path takes — and owned
    /// where it is not. `None` for an id past the file or a deleted record.
    #[inline]
    fn data_ref(&self, id: u32) -> Result<Option<Data<'_>>> {
        if u64::from(id) >= self.count {
            return Ok(None);
        }
        let at = self.header + u64::from(id) * self.record;
        let len = self.record as usize;
        if let Some(slice) = self.file.as_slice() {
            let start = usize::try_from(at).ok().and_then(|s| slice.get(s..s + len));
            let Some(record) = start else {
                return Err(Error::corrupt(self.file.path(), at, "entity record out of range"));
            };
            if le_i32(record, 0) == DELETED {
                return Ok(None);
            }
            return Ok(Some(Data::Mapped(&record[9..])));
        }
        let r = self.file.read(at, len)?;
        if le_i32(&r, 0) == DELETED {
            return Ok(None);
        }
        Ok(Some(Data::Owned(r[9..].to_vec())))
    }
}

/// The entity files of a classic database: the four id-referenced namebases
/// the format requires, and `.cbe` teams when the set has the file.
#[derive(Debug)]
pub struct Entities {
    codepage: CodePage,
    players: EntityFile,
    tournaments: EntityFile,
    annotators: EntityFile,
    sources: EntityFile,
    teams: Option<EntityFile>,
}

impl Entities {
    /// Opens the entity files sharing `stem`'s path (extension appended,
    /// resolved case-insensitively). The four namebases must be present;
    /// `.cbe` is optional.
    pub fn open(stem: &Path) -> Result<Self> {
        Self::open_with_mode(stem, crate::file::ReadMode::from_environment())
    }

    /// Open all entity files using explicit I/O policy.
    pub fn open_with_mode(stem: &Path, mode: crate::file::ReadMode) -> Result<Self> {
        let file = |ext: &str| super::sibling(stem, ext);
        let optional = match EntityFile::open(file(".cbe"), 50, mode) {
            Ok(f) => Some(f),
            Err(Error::Io { .. }) => None,
            Err(e) => return Err(e),
        };
        Ok(Entities {
            codepage: CodePage::WESTERN,
            players: EntityFile::open(file(".cbp"), 50, mode)?,
            tournaments: EntityFile::open(file(".cbt"), 0x4a, mode)?,
            annotators: EntityFile::open(file(".cbc"), 45, mode)?,
            sources: EntityFile::open(file(".cbs"), 25, mode)?,
            teams: optional,
        })
    }

    /// Parse an explicit set of immutable entity sources using the native wire decoder.
    #[cfg(feature = "portable-source")]
    pub fn from_files(
        players: DbFile,
        tournaments: DbFile,
        annotators: DbFile,
        sources: DbFile,
        teams: Option<DbFile>,
    ) -> Result<Self> {
        Ok(Self {
            codepage: CodePage::WESTERN,
            players: EntityFile::from_file(players, 50)?,
            tournaments: EntityFile::from_file(tournaments, 0x4a)?,
            annotators: EntityFile::from_file(annotators, 45)?,
            sources: EntityFile::from_file(sources, 25)?,
            teams: teams.map(|f| EntityFile::from_file(f, 50)).transpose()?,
        })
    }

    /// Select an explicit legacy fallback before the immutable reader is shared.
    pub fn with_codepage(mut self, page: CodePage) -> Self {
        self.codepage = page;
        self
    }
    /// Active legacy namebase fallback (valid UTF-8 always wins).
    pub fn codepage(&self) -> CodePage {
        self.codepage
    }

    /// Records in each file, deleted ones included: players, tournaments,
    /// annotators, sources.
    pub fn counts(&self) -> [u64; 4] {
        [self.players.count, self.tournaments.count, self.annotators.count, self.sources.count]
    }

    /// Records in `.cbe` (teams), 0 when the set has no such file.
    pub fn team_count(&self) -> u64 {
        self.teams.as_ref().map_or(0, EntityFile::count)
    }

    fn of(&self, entity: Entity) -> Option<&EntityFile> {
        Some(match entity {
            Entity::Player => &self.players,
            Entity::Tournament => &self.tournaments,
            Entity::Annotator => &self.annotators,
            Entity::Source => &self.sources,
            Entity::Team => self.teams.as_ref()?,
        })
    }

    /// Path of the requested namebase, when present.
    pub fn path(&self, entity: Entity) -> Option<&Path> {
        self.of(entity).map(|f| f.file.path())
    }

    /// Whether borrowed raw name fields can be returned without disk I/O.
    /// Missing optional namebases behave as mapped empty sources.
    pub fn name_is_mapped(&self, entity: Entity) -> bool {
        self.of(entity).is_none_or(|f| f.file.as_slice().is_some())
    }

    /// Borrow raw name fields from a mapped namebase. Missing/deleted or
    /// blank first fields yield None. Use with_name_fields in positioned mode.
    pub fn name_fields(&self, entity: Entity, id: u32) -> Result<Option<(&[u8], &[u8])>> {
        let Some(f) = self.of(entity) else { return Ok(None) };
        if u64::from(id) >= f.count {
            return Ok(None);
        }
        let at = f.header + u64::from(id) * f.record;
        let bytes = f
            .file
            .slice_at(at, f.record as usize)
            .ok_or_else(|| Error::corrupt(f.file.path(), at, "borrowed name requires mapping"))?;
        if le_i32(bytes, 0) == DELETED {
            return Ok(None);
        }
        Ok(name_fields(entity, &bytes[9..]))
    }

    /// Resolve raw fields for a callback, with a bounded stack buffer when
    /// positioned. No full-record allocation is needed.
    pub fn with_name_fields<T>(
        &self,
        entity: Entity,
        id: u32,
        callback: impl FnOnce(Option<(&[u8], &[u8])>) -> T,
    ) -> Result<T> {
        let Some(f) = self.of(entity) else { return Ok(callback(None)) };
        // The mapped path borrows the validated record directly. Keep
        // positioned I/O and its stack scratch in the existing fallback.
        if let Some(mapped) = f.file.as_slice() {
            if u64::from(id) >= f.count {
                return Ok(callback(None));
            }
            let at = f.header + u64::from(id) * f.record;
            let bytes = usize::try_from(at)
                .ok()
                .and_then(|start| start.checked_add(f.record as usize).and_then(|end| mapped.get(start..end)))
                .ok_or_else(|| Error::corrupt(f.file.path(), at, "entity record out of range"))?;
            return Ok(callback(if le_i32(bytes, 0) == DELETED { None } else { name_fields(entity, &bytes[9..]) }));
        }
        let (a, b) = entity.widths();
        f.with_prefix(id, a + b, |data| callback(data.and_then(|d| name_fields(entity, d))))
    }

    /// Enumerate nonblank live names in physical order, using bounded windows
    /// for positioned files. Raw bytes are valid for the callback only.
    pub fn visit_names(&self, entity: Entity, each: impl FnMut(u32, &[u8], &[u8]) -> Result<()>) -> Result<()> {
        self.visit_names_until(entity, || false, each).map(|_| ())
    }

    /// Enumerate names with cancellation between bounded reads and record groups.
    /// Returns false if interrupted; errors retain their original meaning.
    pub fn visit_names_until(
        &self,
        entity: Entity,
        cancelled: impl Fn() -> bool,
        mut each: impl FnMut(u32, &[u8], &[u8]) -> Result<()>,
    ) -> Result<bool> {
        if cancelled() {
            return Ok(false);
        }
        let Some(f) = self.of(entity) else { return Ok(true) };
        f.visit(cancelled, |id, data| {
            if let Some((a, b)) = name_fields(entity, data) {
                each(id, a, b)?;
            }
            Ok(())
        })
    }

    /// The stored data of entity `id`, which [`Self::player`] and the others
    /// decode, or `None` for an id past the file or a deleted record. A
    /// name's bytes up to its terminating zero are its length in the field,
    /// whatever its encoding.
    pub fn data(&self, entity: Entity, id: u32) -> Result<Option<Vec<u8>>> {
        match self.of(entity) {
            Some(f) => f.data(id),
            None => Ok(None),
        }
    }

    /// The player of `id`; `None` for an id past the file or a deleted record.
    /// A blank record decodes to empty strings, not an error.
    pub fn player(&self, id: u32) -> Result<Option<Player>> {
        Ok(self.player_into(id, &mut NameBuf::new(), &mut NameBuf::new())?.map(|(last, first)| Player {
            last: last.to_owned(),
            first: first.to_owned(),
            fide_id: 0,
        }))
    }

    /// The player of `id` decoded into the caller's buffers: `(last, first)`
    /// borrowed from them, or `None` for an id past the file or a deleted
    /// record. The same text as [`Entities::player`], without the per-lookup
    /// record `Vec` and the two `String`s — the PGN export's tag path.
    pub fn player_into<'b>(
        &self,
        id: u32,
        last: &'b mut NameBuf,
        first: &'b mut NameBuf,
    ) -> Result<Option<(&'b str, &'b str)>> {
        let present = self.players.with_prefix(id, 50, |data| {
            if let Some(data) = data {
                last.set_with_codepage(&data[..30], self.codepage);
                first.set_with_codepage(&data[30..50], self.codepage);
                true
            } else {
                false
            }
        })?;
        Ok(present.then(|| (last.as_str(), first.as_str())))
    }

    /// The tournament of `id`.
    pub fn tournament(&self, id: u32) -> Result<Option<Tournament>> {
        let (mut title, mut place) = (NameBuf::new(), NameBuf::new());
        self.tournaments.with_clamped_prefix(id, 0x52, |data| {
            data.map(|data| {
                title.set_with_codepage(&data[..40], self.codepage);
                place.set_with_codepage(&data[40..70], self.codepage);
                let start = Date(le_i32(data, 0x46));
                let event_type = data.get(0x4a).copied().unwrap_or(0);
                let is_team = data.get(0x4b).copied().unwrap_or(0) & 1 != 0;
                let country = data.get(0x4c).copied().unwrap_or(0);
                let event_category = data.get(0x4e).copied().unwrap_or(0);
                let rounds = data.get(0x50..0x52).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
                Tournament {
                    title: title.as_str().to_owned(),
                    place: place.as_str().to_owned(),
                    start,
                    event_type,
                    is_team,
                    country,
                    event_category,
                    rounds,
                    latitude: None,
                    longitude: None,
                }
            })
        })
    }

    /// The tournament of `id` decoded into the caller's buffers: its start date
    /// and `(title, place)` borrowed from them, or `None` for an id past the
    /// file or a deleted record. The same text as [`Entities::tournament`].
    pub fn tournament_into<'b>(
        &self,
        id: u32,
        title: &'b mut NameBuf,
        place: &'b mut NameBuf,
    ) -> Result<Option<(Date, &'b str, &'b str)>> {
        let start = self.tournaments.with_prefix(id, 74, |data| {
            data.map(|data| {
                title.set_with_codepage(&data[..40], self.codepage);
                place.set_with_codepage(&data[40..70], self.codepage);
                Date(le_i32(data, 0x46))
            })
        })?;
        Ok(start.map(|date| (date, title.as_str(), place.as_str())))
    }

    /// The annotator of `id`.
    pub fn annotator(&self, id: u32) -> Result<Option<String>> {
        self.annotators.with_prefix(id, 45, |data| data.map(|d| text_with_codepage(d, self.codepage)))
    }

    /// The source's title of `id`.
    pub fn source(&self, id: u32) -> Result<Option<String>> {
        self.sources.with_prefix(id, 25, |data| data.map(|d| text_with_codepage(d, self.codepage)))
    }

    /// The full `.cbs` source metadata for `id`.
    pub fn source_info(&self, id: u32) -> Result<Option<Source>> {
        self.sources.with_clamped_prefix(id, 52, |data| {
            data.map(|data| {
                let title = text_with_codepage(&data[..data.len().min(25)], self.codepage);
                let publisher =
                    if data.len() >= 41 { text_with_codepage(&data[25..41], self.codepage) } else { String::new() };
                let date = if data.len() >= 45 { Date(le_i32(data, 41)) } else { Date(0) };
                let version_date = if data.len() >= 49 { Date(le_i32(data, 45)) } else { Date(0) };
                let version = data.get(49).copied().map_or(0, u16::from);
                let quality = data.get(50).copied().map_or(0, u16::from);
                Source { title, publisher, date, version_date, version, quality }
            })
        })
    }

    /// Full `.cbe` team record (`name`, `number`, `has_year`, `year`, `country`) of `id`.
    pub fn team_info(&self, id: u32) -> Result<Option<Team>> {
        match &self.teams {
            Some(teams) => teams.with_clamped_prefix(id, 55, |data| {
                data.map(|data| {
                    let has_structured_tail = data.len() >= 55 && data[46..49] == [0, 0, 0];
                    let name_width = if has_structured_tail { 45 } else { data.len().min(50) };
                    let name = text_with_codepage(&data[..name_width], self.codepage);
                    if has_structured_tail {
                        Team {
                            name,
                            number: data[45],
                            has_year: data[49] & 1 != 0,
                            year: u16::from_le_bytes([data[50], data[51]]),
                            country: data[54],
                        }
                    } else {
                        Team { name, number: 0, has_year: false, year: 0, country: 0 }
                    }
                })
            }),
            None => Ok(None),
        }
    }

    /// The team or club display name of `id` (with Roman suffix when `number >= 2`).
    pub fn team(&self, id: u32) -> Result<Option<String>> {
        match &self.teams {
            Some(teams) => teams.with_clamped_prefix(id, 50, |data| {
                data.map(|data| {
                    let has_structured_tail = data.len() >= 50 && data[46..49] == [0, 0, 0];
                    let name_width = if has_structured_tail { 45 } else { data.len().min(50) };
                    let name = text_with_codepage(&data[..name_width], self.codepage);
                    let number = if has_structured_tail { data[45] } else { 0 };
                    format_team_name(&name, number)
                })
            }),
            None => Ok(None),
        }
    }
}

/// One of the entity files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity {
    /// `.cbp`: players.
    Player,
    /// `.cbt`: tournaments.
    Tournament,
    /// `.cbc`: annotators.
    Annotator,
    /// `.cbs`: sources.
    Source,
    /// `.cbe`: teams and clubs.
    Team,
}

impl Entity {
    fn widths(self) -> (usize, usize) {
        match self {
            Self::Player => (30, 20),
            Self::Tournament => (40, 30),
            Self::Annotator => (45, 0),
            Self::Source => (25, 0),
            Self::Team => (50, 0),
        }
    }
}

fn name_fields(entity: Entity, data: &[u8]) -> Option<(&[u8], &[u8])> {
    fn trim(field: &[u8]) -> &[u8] {
        &field[..field.iter().position(|&b| b == 0).unwrap_or(field.len())]
    }
    let (a, b) = entity.widths();
    let last = trim(data.get(..a)?);
    if last.is_empty() {
        return None;
    }
    Some((last, trim(data.get(a..a + b)?)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cbvault_fixtures::classic::Builder;

    #[test]
    fn physical_names_match_typed_metadata_in_both_modes() {
        use crate::file::ReadMode;
        let mut b = Builder::new();
        let live = b.player("Keres", "Paul");
        let legacy = b.player("Xric", "Jean");
        let deleted = b.player("Removed", "Name");
        let blank = b.player("", "");
        let event = b.tournament("Café", "Paris");
        let db = b.write("single-classic-name-parser");
        let path = db.base().with_extension("cbp");
        let mut bytes = std::fs::read(&path).unwrap();
        let at = bytes.windows(4).position(|b| b == b"Xric").unwrap();
        bytes[at] = 0xc9;
        let header = 28 + le_i32(&bytes, 0x18) as usize;
        let stride = 9 + le_i32(&bytes, 0x0c) as usize;
        let at = header + deleted as usize * stride;
        bytes[at..at + 4].copy_from_slice(&DELETED.to_le_bytes());
        std::fs::write(&path, bytes).unwrap();
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let entities = Entities::open_with_mode(&db.base(), mode).unwrap();
            let mut ids = Vec::new();
            entities
                .visit_names(Entity::Player, |id, a, b| {
                    let mut x = NameBuf::new();
                    let mut y = NameBuf::new();
                    x.set(a);
                    y.set(b);
                    let typed = entities.player(id)?.unwrap();
                    assert_eq!((typed.last.as_str(), typed.first.as_str()), (x.as_str(), y.as_str()));
                    ids.push(id);
                    Ok(())
                })
                .unwrap();
            assert_eq!(ids, [0, 1, live, legacy]);
            assert_eq!(entities.player(legacy).unwrap().unwrap().last, "Éric");
            assert!(entities.player(deleted).unwrap().is_none());
            assert_eq!(entities.player(blank).unwrap().unwrap().last, "");
            for id in [deleted, blank, u32::MAX] {
                assert!(entities.with_name_fields(Entity::Player, id, |n| n.is_none()).unwrap());
            }
            let typed = entities.tournament(event).unwrap().unwrap();
            assert_eq!((typed.title.as_str(), typed.place.as_str()), ("Café", "Paris"));
            entities
                .with_name_fields(Entity::Tournament, event, |n| {
                    let (a, b) = n.unwrap();
                    assert_eq!((a, b), ("Café".as_bytes(), b"Paris".as_slice()));
                })
                .unwrap();
        }
    }

    /// Owned and borrowed access return the same text, for a blank record, a
    /// plain name and a Windows-1252 name.
    #[test]
    fn borrowed_and_owned_entity_access_agree() {
        let mut b = Builder::new();
        b.player("Keres", "Paul");
        b.player("Sch\u{fc}ler", "H.");
        b.player("", "");
        b.tournament("Paris", "FRA");
        let db = b.write("entity-access");
        let entities = Entities::open(&db.base()).expect("namebases");
        let mut last = NameBuf::new();
        let mut first = NameBuf::new();
        for id in [0u32, 1, 2, 3, 99] {
            let owned = entities.player(id).expect("a player");
            let borrowed = entities.player_into(id, &mut last, &mut first).expect("a player");
            match (owned, borrowed) {
                (None, None) => {}
                (Some(p), Some((l, f))) => {
                    assert_eq!((p.last.as_str(), p.first.as_str()), (l, f), "player {id}");
                }
                (a, b) => panic!("player {id}: owned {a:?} against borrowed {b:?}"),
            }
        }
        let (mut title, mut place) = (NameBuf::new(), NameBuf::new());
        for id in [0u32, 1, 99] {
            let owned = entities.tournament(id).expect("a tournament");
            let borrowed = entities.tournament_into(id, &mut title, &mut place).expect("a tournament");
            match (owned, borrowed) {
                (None, None) => {}
                (Some(t), Some((start, ti, pl))) => {
                    assert_eq!((t.start, t.title.as_str(), t.place.as_str()), (start, ti, pl), "tournament {id}");
                }
                (a, b) => panic!("tournament {id}: owned {a:?} against borrowed {b:?}"),
            }
        }
    }
}
