// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! `.2lid`: entity database for players, tournaments, sources, teams and game tags.

use std::borrow::Cow;
use std::ops::Range;
use std::path::Path;

use super::bytes::{be_i32, be_i64, le_i32, le_i64};
use crate::error::{Error, Result};
use crate::file::DbFile;
use crate::game::annotations::language;
use crate::game::{Date, GameTagEntry, Player, Source, Team, Tournament, format_team_name};

/// Largest container size accepted; real ones are at most 1,120 bytes.
const MAX_CONTAINER: i32 = 1 << 20;
/// Largest entity-file header accepted.
const MAX_ENTITY_HEADER: usize = 64 << 10;
/// Largest block of one id's containers read whole.
const MAX_RUN_BLOCK: usize = 64 << 10;

/// Deleted `.2lid` slot marker: 16-byte payload starting with this 8-byte sentinel + `i64` next deleted id.
const DEL_MAGIC: [u8; 8] = [0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99];
const DEL_PAYLOAD_LEN: usize = 16;

/// Entity type index for players (also stores annotators and authors in 6-type `.2lid`).
pub const PLAYER: usize = 0;
/// Entity type index for tournaments.
pub const TOURNAMENT: usize = 1;
/// Entity type index for sources in 6-type `.2lid`.
pub const SOURCE: usize = 2;
/// Reserved entity type index 3 in 6-type `.2lid` (empty in observed real databases).
pub const RESERVED: usize = 3;
/// Entity type index for teams in 6-type `.2lid`.
pub const TEAM: usize = 4;
/// Entity type index for game tags (titles for games, analyses, and guiding texts) in 6-type `.2lid`.
pub const GAME_TAG: usize = 5;

/// Two entity display fields, borrowed from the mapping or owned when necessary.
pub type EntityName<'a> = (Cow<'a, str>, Cow<'a, str>);

/// The `.2lid` entity file reader.
#[derive(Debug)]
pub struct Entities {
    file: DbFile,
    len: u64,
    header_size: usize,
    /// (container size, count, first deleted id) per type
    types: Vec<(usize, i64, i64)>,
    container_offset: Vec<usize>,
    block_size: usize,
}

impl Entities {
    /// Opens the entity file at `path`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let file = DbFile::open(path.as_ref().to_path_buf())?;
        Self::new(file)
    }

    /// Wraps an already opened [`DbFile`].
    pub fn new(file: DbFile) -> Result<Self> {
        let len = file.len()?;
        if len < 8 {
            return Err(Error::corrupt(file.path(), 0, ".2lid too short for header"));
        }
        let bad = |what: String| Error::corrupt(file.path(), 0, format!(".2lid header: {what}"));
        let head = file.read(0, 8)?;
        let header_size_be = be_i32(&head, 0);
        let header_size_le = le_i32(&head, 0);
        let is_le = !(64..=MAX_ENTITY_HEADER as i32).contains(&header_size_be)
            && (64..=MAX_ENTITY_HEADER as i32).contains(&header_size_le);
        let (header_size, ntypes) =
            if is_le { (header_size_le, le_i32(&head, 4)) } else { (header_size_be, be_i32(&head, 4)) };
        if !(1..=32).contains(&ntypes) {
            return Err(bad(format!("{ntypes} entity types")));
        }
        let ntypes = ntypes as usize;
        let header_size = usize::try_from(header_size).map_err(|_| bad(format!("size {header_size}")))?;
        if 8 + 20 * ntypes > header_size || header_size as u64 > len || header_size > MAX_ENTITY_HEADER {
            return Err(bad(format!("size {header_size} for {ntypes} types in a {len}-byte file")));
        }
        let d = file.read(0, header_size)?;
        let mut types = Vec::with_capacity(ntypes);
        let mut container_offset = Vec::with_capacity(ntypes);
        let mut block_size = 0usize;
        for i in 0..ntypes {
            let o = 8 + 20 * i;
            let (size, count, first_del) = if is_le {
                (le_i32(&d, o), le_i64(&d, o + 4), le_i64(&d, o + 12))
            } else {
                (be_i32(&d, o), be_i64(&d, o + 4), be_i64(&d, o + 12))
            };
            if !(0..=MAX_CONTAINER).contains(&size) {
                return Err(bad(format!("type {i} container size {size}")));
            }
            if count < 0 {
                return Err(bad(format!("type {i} count {count}")));
            }
            types.push((size as usize, count, first_del));
            container_offset.push(block_size);
            block_size += size as usize;
        }
        Ok(Entities { file, len, header_size, types, container_offset, block_size })
    }

    /// Whether valid UTF-8 name fields can borrow the mapping.
    pub fn is_mapped(&self) -> bool {
        self.file.as_slice().is_some()
    }

    /// Number of registered entities of type `typ`.
    pub fn count(&self, typ: usize) -> i64 {
        self.types.get(typ).map_or(0, |t| t.1)
    }

    /// Entity counts `[players, tournaments, game_tags, sources]`.
    pub fn counts(&self) -> [u32; 4] {
        [
            self.count(PLAYER).max(0) as u32,
            self.count(TOURNAMENT).max(0) as u32,
            self.count(GAME_TAG).max(0) as u32,
            self.count(SOURCE).max(0) as u32,
        ]
    }

    /// Number of registered team entities.
    pub fn team_count(&self) -> i64 {
        self.count(TEAM)
    }

    /// Stored count of type `typ` bounded by file size.
    pub fn stored_count(&self, typ: usize) -> i64 {
        let Some(&(_, count, _)) = self.types.get(typ) else { return 0 };
        if self.block_size == 0 {
            return 0;
        }
        let start = (self.header_size + self.container_offset[typ]) as u64;
        let fit = self.len.saturating_sub(start).div_ceil(self.block_size as u64);
        count.min(i64::try_from(fit).unwrap_or(i64::MAX))
    }

    /// Raw payload bytes of entity `id` of type `typ`.
    pub fn raw(&self, typ: usize, id: i64) -> Result<Option<Vec<u8>>> {
        self.raw_within(typ, id, usize::MAX)
    }

    /// Reads at most `limit` bytes of entity `id` of type `typ`.
    pub fn raw_within(&self, typ: usize, id: i64, limit: usize) -> Result<Option<Vec<u8>>> {
        Ok(self.raw_cow_within(typ, id, limit)?.map(Cow::into_owned))
    }

    /// Reads the entity payload, borrowing the validated mapped bytes when
    /// possible and owning the positioned-read fallback otherwise.
    fn raw_cow_within(&self, typ: usize, id: i64, limit: usize) -> Result<Option<Cow<'_, [u8]>>> {
        let Some((o, want)) = self.payload_location(typ, id, limit) else { return Ok(None) };
        if let Some(buf) = self.file.slice_at(o, want) {
            return Ok(payload_slice(buf, limit).map(Cow::Borrowed));
        }
        let mut buf = self.file.read(o, want)?;
        let Some(n) = payload_slice(&buf, limit).map(<[u8]>::len) else { return Ok(None) };
        buf.truncate(4 + n);
        buf.drain(..4);
        Ok(Some(Cow::Owned(buf)))
    }

    fn payload_location(&self, typ: usize, id: i64, limit: usize) -> Option<(u64, usize)> {
        let &(size, count, _) = self.types.get(typ)?;
        if id < 0 || id >= count {
            return None;
        }
        let o = u64::try_from(id)
            .ok()
            .and_then(|id| id.checked_mul(self.block_size as u64))
            .and_then(|o| o.checked_add(self.header_size as u64))
            .and_then(|o| o.checked_add(self.container_offset[typ] as u64))?;
        let want = (size as u64).min(self.len.saturating_sub(o)).min(limit.saturating_add(4) as u64) as usize;
        if want < 4 {
            return None;
        }
        Some((o, want))
    }

    fn raw_into<'a>(&'a self, typ: usize, id: i64, scratch: &'a mut Vec<u8>) -> Result<Option<&'a [u8]>> {
        let Some((offset, len)) = self.payload_location(typ, id, usize::MAX) else { return Ok(None) };
        if let Some(bytes) = self.file.slice_at(offset, len) {
            return Ok(payload_slice(bytes, usize::MAX));
        }
        if len > scratch.len() {
            scratch
                .try_reserve(len - scratch.len())
                .map_err(|_| Error::corrupt(self.file.path(), offset, "entity scratch allocation failed"))?;
        }
        scratch.resize(len, 0);
        self.file.read_into(offset, scratch)?;
        Ok(payload_slice(scratch, usize::MAX))
    }

    /// Player display fields borrowing the mapping or caller's reusable
    /// positioned storage. Invalid UTF-8 retains lossy decoding semantics.
    pub fn player_name_into<'a>(&'a self, id: i64, scratch: &'a mut Vec<u8>) -> Result<Option<EntityName<'a>>> {
        Ok(self.raw_into(PLAYER, id, scratch)?.and_then(player_fields))
    }

    /// Tournament title and place using reusable positioned storage.
    pub fn tournament_name_into<'a>(&'a self, id: i64, scratch: &'a mut Vec<u8>) -> Result<Option<EntityName<'a>>> {
        Ok(self.raw_into(TOURNAMENT, id, scratch)?.and_then(tournament_fields))
    }

    /// Source title using reusable positioned storage.
    pub fn source_name_into<'a>(&'a self, id: i64, scratch: &'a mut Vec<u8>) -> Result<Option<Cow<'a, str>>> {
        Ok(self.raw_into(SOURCE, id, scratch)?.and_then(|raw| Cursor(raw, 0).text()))
    }

    /// Player display fields, borrowed from the mapping for valid UTF-8.
    /// Unmapped data and invalid UTF-8 retain the old owned/lossy semantics.
    pub fn player_name(&self, id: i64) -> Result<Option<EntityName<'_>>> {
        Ok(match self.raw_cow_within(PLAYER, id, usize::MAX)? {
            Some(Cow::Borrowed(raw)) => player_fields(raw),
            Some(Cow::Owned(raw)) => player_of(&raw).map(|p| (Cow::Owned(p.last), Cow::Owned(p.first))),
            None => None,
        })
    }

    /// Tournament title and place, borrowed where the record permits.
    pub fn tournament_name(&self, id: i64) -> Result<Option<EntityName<'_>>> {
        Ok(match self.raw_cow_within(TOURNAMENT, id, usize::MAX)? {
            Some(Cow::Borrowed(raw)) => tournament_fields(raw),
            Some(Cow::Owned(raw)) => tournament_of(&raw).map(|t| (Cow::Owned(t.title), Cow::Owned(t.place))),
            None => None,
        })
    }

    /// Enumerate valid entity name fields in ascending ID order for `typ`
    /// (`PLAYER`, `TOURNAMENT`, `SOURCE`, `TEAM`, or `GAME_TAG`). Positioned
    /// reads use bounded windows; mapped reads borrow them. The callback
    /// borrows the current fields only, including any lossy UTF-8 replacement.
    /// Empty, deleted, or malformed slots do not yield a name.
    pub fn visit_names(&self, typ: usize, visit: impl FnMut(i64, &str, &str) -> Result<()>) -> Result<()> {
        self.visit_names_until(typ, || false, visit).map(|_| ())
    }

    /// Visit canonical names, stopping between bounded read windows.
    /// A cancelled enumeration never reports itself as complete.
    pub fn visit_names_until(
        &self,
        typ: usize,
        cancelled: impl Fn() -> bool,
        mut visit: impl FnMut(i64, &str, &str) -> Result<()>,
    ) -> Result<bool> {
        if cancelled() {
            return Ok(false);
        }
        if !matches!(typ, PLAYER | TOURNAMENT | SOURCE | TEAM | GAME_TAG) {
            return Err(Error::corrupt(
                self.file.path(),
                0,
                "name enumeration requires player, tournament, source, team or game tag type",
            ));
        }
        let end = self.stored_count(typ).max(0);
        let mut scratch = vec![0; 256 * 1024];
        let mut id = 0;
        while id < end {
            if cancelled() {
                return Ok(false);
            }
            let n = self.read_within(typ, id..end, &mut scratch, usize::MAX, &mut |raw| {
                if let Some(raw) = raw {
                    let mut c = Cursor(raw, 0);
                    match typ {
                        PLAYER => {
                            if let Some((last, first)) = c.text().zip(c.text()) {
                                visit(id, &last, &first)?;
                            }
                        }
                        TOURNAMENT => {
                            if let Some((place, title)) = c.text().zip(c.text())
                                && c.i32().is_some()
                            {
                                visit(id, &title, &place)?;
                            }
                        }
                        SOURCE => {
                            if let Some(title) = c.text() {
                                visit(id, &title, "")?;
                            }
                        }
                        TEAM => {
                            if let Some(name) = c.text().filter(|s| !s.is_empty()) {
                                visit(id, &name, "")?;
                            }
                        }
                        GAME_TAG => {
                            if let Some(count) = c.i32() {
                                for _ in 0..count.max(0) {
                                    if c.i32().is_none() {
                                        break;
                                    }
                                    let Some(title) = c.text() else { break };
                                    if !title.is_empty() {
                                        visit(id, &title, "")?;
                                        break;
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                id += 1;
                Ok::<(), Error>(())
            })?;
            if n == 0 {
                break;
            }
        }
        Ok(!cancelled())
    }

    /// Reads consecutive records in batches.
    pub fn read_within<E: From<Error>>(
        &self,
        typ: usize,
        ids: Range<i64>,
        buf: &mut [u8],
        limit: usize,
        each: &mut impl FnMut(Option<&[u8]>) -> std::result::Result<(), E>,
    ) -> std::result::Result<u64, E> {
        let first = ids.start;
        let Ok(wanted) = u64::try_from(ids.end.saturating_sub(first)) else { return Ok(0) };
        if wanted == 0 {
            return Ok(0);
        }
        let (size, count) = self.types.get(typ).map_or((0, 0), |t| (t.0, t.1));
        let start = u64::try_from(first)
            .ok()
            .filter(|_| first < count)
            .and_then(|id| id.checked_mul(self.block_size as u64))
            .and_then(|o| o.checked_add((self.header_size + self.container_offset[typ]) as u64))
            .filter(|&o| o < self.len);
        let fit = match buf.len().checked_sub(size) {
            Some(rest) if size > 0 && self.block_size <= MAX_RUN_BLOCK => 1 + rest / self.block_size,
            _ => 0,
        };
        let Some(start) = start.filter(|_| fit > 0) else {
            let raw = self.raw_within(typ, first, limit)?;
            each(raw.as_deref())?;
            return Ok(1);
        };
        let stored = u64::try_from(count - first).unwrap_or(u64::MAX);
        let n = (fit as u64).min(wanted).min(stored);
        let end = (start + (n - 1) * self.block_size as u64 + size as u64).min(self.len);
        let len = (end - start) as usize;
        let span = if let Some(mapped) = self.file.slice_at(start, len) {
            mapped
        } else {
            let span = &mut buf[..len];
            self.file.read_into(start, span)?;
            span
        };
        for i in 0..n as usize {
            let at = i * self.block_size;
            let avail = size.min(span.len().saturating_sub(at));
            each(payload_slice(&span[at..at + avail], limit))?;
        }
        Ok(n)
    }

    /// Decodes player entity `id`.
    pub fn player(&self, id: i64) -> Result<Option<Player>> {
        self.player_within(id, usize::MAX)
    }

    /// Decodes player entity `id` within `limit` bytes.
    pub fn player_within(&self, id: i64, limit: usize) -> Result<Option<Player>> {
        Ok(self.raw_cow_within(PLAYER, id, limit)?.and_then(|r| player_of(&r)))
    }

    /// Reads player entities in batch.
    pub fn read_players_within<E: From<Error>>(
        &self,
        ids: Range<i64>,
        buf: &mut [u8],
        limit: usize,
        each: &mut impl FnMut(Option<Player>) -> std::result::Result<(), E>,
    ) -> std::result::Result<u64, E> {
        self.read_within(PLAYER, ids, buf, limit, &mut |r| each(r.and_then(player_of)))
    }

    /// Decodes tournament entity `id`.
    pub fn tournament(&self, id: i64) -> Result<Option<Tournament>> {
        self.tournament_within(id, usize::MAX)
    }

    /// Decodes tournament entity `id` within `limit` bytes.
    pub fn tournament_within(&self, id: i64, limit: usize) -> Result<Option<Tournament>> {
        Ok(self.raw_cow_within(TOURNAMENT, id, limit)?.and_then(|r| tournament_of(&r)))
    }

    /// Reads tournament entities in batch.
    pub fn read_tournaments_within<E: From<Error>>(
        &self,
        ids: Range<i64>,
        buf: &mut [u8],
        limit: usize,
        each: &mut impl FnMut(Option<Tournament>) -> std::result::Result<(), E>,
    ) -> std::result::Result<u64, E> {
        self.read_within(TOURNAMENT, ids, buf, limit, &mut |r| each(r.and_then(tournament_of)))
    }

    /// Decodes the first non-empty title of game tag entity `id`.
    pub fn title(&self, id: i64) -> Result<Option<String>> {
        self.title_within(id, usize::MAX)
    }

    /// Decodes the first non-empty title of game tag `id` within `limit` bytes.
    pub fn title_within(&self, id: i64, limit: usize) -> Result<Option<String>> {
        let mut first = None;
        self.visit_game_tags(id, limit, |_, text| {
            if first.is_none() && !text.is_empty() {
                first = Some(text.into_owned());
            }
        })?;
        Ok(first)
    }

    /// Decodes all localized game-tag entries for `id`.
    pub fn game_tags(&self, id: i64) -> Result<Vec<GameTagEntry>> {
        let mut out = Vec::new();
        self.visit_game_tags(id, usize::MAX, |raw_language, text| {
            let lang = u8::try_from(raw_language).map_or(language::ANY, language::from_nation);
            out.push(GameTagEntry { raw_language, language: lang, text: text.into_owned() });
        })?;
        Ok(out)
    }

    fn visit_game_tags(&self, id: i64, limit: usize, mut visit: impl FnMut(u32, Cow<'_, str>)) -> Result<()> {
        if id < 0 {
            return Ok(());
        }
        let Some((offset, want)) = self.payload_location(GAME_TAG, id, limit) else {
            return Err(Error::corrupt(self.file.path(), 0, "invalid localized game tag reference"));
        };
        let bad = || Error::corrupt(self.file.path(), offset, "malformed localized game tag");
        let block = match self.file.slice_at(offset, want) {
            Some(bytes) => Cow::Borrowed(bytes),
            None => Cow::Owned(self.file.read(offset, want)?),
        };
        let n = usize::try_from(le_i32(&block, 0)).map_err(|_| bad())?;
        if n == 0 {
            return Ok(());
        }
        let r = block.get(4..4 + n).ok_or_else(bad)?;
        if n == DEL_PAYLOAD_LEN && r.starts_with(&DEL_MAGIC) {
            return Ok(());
        }
        let mut c = Cursor(r, 0);
        let count = usize::try_from(c.i32().ok_or_else(bad)?).map_err(|_| bad())?;
        if count > r.len().saturating_sub(4) / 8 {
            return Err(bad());
        }
        for _ in 0..count {
            let language = c.u32().ok_or_else(bad)?;
            let text = c.text().ok_or_else(bad)?;
            visit(language, text);
        }
        Ok(())
    }

    /// Decodes source title entity `id`.
    pub fn source(&self, id: i64) -> Result<Option<String>> {
        self.source_within(id, usize::MAX)
    }

    /// Decodes full source metadata (`title`, `publisher`, dates, `version`, `quality`) for `id`.
    pub fn source_info(&self, id: i64) -> Result<Option<Source>> {
        self.source_info_within(id, usize::MAX)
    }

    /// Decodes full source metadata within `limit` bytes.
    pub fn source_info_within(&self, id: i64, limit: usize) -> Result<Option<Source>> {
        Ok(self.raw_cow_within(SOURCE, id, limit)?.and_then(|r| source_of(&r)))
    }

    /// Decodes source title entity `id`, borrowing valid UTF-8 from mapped data.
    pub fn source_name(&self, id: i64) -> Result<Option<Cow<'_, str>>> {
        self.single_string_borrowed(SOURCE, id, usize::MAX, true)
    }

    /// Decodes source title entity `id` within `limit` bytes.
    pub fn source_within(&self, id: i64, limit: usize) -> Result<Option<String>> {
        Ok(self.single_string_borrowed(SOURCE, id, limit, true)?.map(Cow::into_owned))
    }

    /// Decodes full team metadata (`name`, `number`, `has_year`, `year`, `country`) for `id`.
    pub fn team_info(&self, id: i64) -> Result<Option<Team>> {
        self.team_info_within(id, usize::MAX)
    }

    /// Decodes full team metadata within `limit` bytes.
    pub fn team_info_within(&self, id: i64, limit: usize) -> Result<Option<Team>> {
        Ok(self.raw_cow_within(TEAM, id, limit)?.and_then(|r| team_of(&r)))
    }

    /// Decodes team display name entity `id` (with Roman suffix when `number >= 2`).
    /// Empty team names yield `None`.
    pub fn team(&self, id: i64) -> Result<Option<String>> {
        self.team_within(id, usize::MAX)
    }

    /// Decodes team display name entity `id`, borrowing valid UTF-8 from mapped data
    /// when no Roman suffix is needed. Empty team names yield `None`.
    pub fn team_name(&self, id: i64) -> Result<Option<Cow<'_, str>>> {
        self.team_cow_within(id, usize::MAX)
    }

    /// Decodes team display name entity `id` within `limit` bytes. Empty team names yield `None`.
    pub fn team_within(&self, id: i64, limit: usize) -> Result<Option<String>> {
        Ok(self.team_cow_within(id, limit)?.map(Cow::into_owned))
    }

    fn team_cow_within(&self, id: i64, limit: usize) -> Result<Option<Cow<'_, str>>> {
        Ok(match self.raw_cow_within(TEAM, id, limit)? {
            Some(Cow::Borrowed(raw)) => {
                let mut c = Cursor(raw, 0);
                c.text().filter(|s| !s.is_empty()).map(|name| {
                    let num = c.u8().unwrap_or(0);
                    if num >= 2 { Cow::Owned(format_team_name(&name, num)) } else { name }
                })
            }
            Some(Cow::Owned(raw)) => {
                let mut c = Cursor(&raw, 0);
                c.string().filter(|s| !s.is_empty()).map(|name| {
                    let num = c.u8().unwrap_or(0);
                    Cow::Owned(format_team_name(&name, num))
                })
            }
            None => None,
        })
    }

    fn single_string_borrowed(
        &self,
        typ: usize,
        id: i64,
        limit: usize,
        allow_empty: bool,
    ) -> Result<Option<Cow<'_, str>>> {
        Ok(match self.raw_cow_within(typ, id, limit)? {
            Some(Cow::Borrowed(raw)) => Cursor(raw, 0).text().filter(|s| allow_empty || !s.is_empty()),
            Some(Cow::Owned(raw)) => Cursor(&raw, 0).string().filter(|s| allow_empty || !s.is_empty()).map(Cow::Owned),
            None => None,
        })
    }
}

fn payload_slice(block: &[u8], limit: usize) -> Option<&[u8]> {
    let want = block.len().min(limit.saturating_add(4));
    if want < 4 {
        return None;
    }
    let n = usize::try_from(le_i32(block, 0)).ok().filter(|&n| n != 0 && n <= want - 4)?;
    let payload = &block[4..4 + n];
    if n == DEL_PAYLOAD_LEN && payload.starts_with(&DEL_MAGIC) {
        return None;
    }
    Some(payload)
}

fn player_fields(raw: &[u8]) -> Option<EntityName<'_>> {
    let mut c = Cursor(raw, 0);
    c.text().zip(c.text())
}
fn tournament_fields(raw: &[u8]) -> Option<EntityName<'_>> {
    let mut c = Cursor(raw, 0);
    let fields = c.text().zip(c.text()).map(|(place, title)| (title, place));
    c.i32()?;
    fields
}

fn player_of(r: &[u8]) -> Option<Player> {
    let mut c = Cursor(r, 0);
    let last = c.string()?;
    let first = c.string()?;
    let fide_id = c.take(16).and_then(|_| c.u32()).unwrap_or(0);
    Some(Player { last, first, fide_id })
}

fn tournament_of(r: &[u8]) -> Option<Tournament> {
    let mut c = Cursor(r, 0);
    let place = c.string()?;
    let title = c.string()?;
    let start = Date(c.i32()?);
    let event_type = c.u8().unwrap_or(0);
    let is_team = c.u8().unwrap_or(0) & 1 != 0;
    let country = c.u8().unwrap_or(0);
    let _reserved0 = c.u8();
    let event_category = c.u8().unwrap_or(0);
    let _reserved1 = c.u8();
    let rounds = c.u16().unwrap_or(0);
    let (latitude, longitude) = match (c.f32(), c.f32()) {
        (Some(lat), Some(lon)) if (lat != 0.0 || lon != 0.0) && lat.is_finite() && lon.is_finite() => {
            (Some(lat), Some(lon))
        }
        _ => (None, None),
    };
    Some(Tournament { title, place, start, event_type, is_team, country, event_category, rounds, latitude, longitude })
}

fn source_of(r: &[u8]) -> Option<Source> {
    let mut c = Cursor(r, 0);
    let title = c.string()?;
    let publisher = c.string().unwrap_or_default();
    let date = Date(c.i32().unwrap_or(0));
    let version_date = Date(c.i32().unwrap_or(0));
    let version = c.u16().unwrap_or(0);
    let quality = c.u16().unwrap_or(0);
    Some(Source { title, publisher, date, version_date, version, quality })
}

fn team_of(r: &[u8]) -> Option<Team> {
    let mut c = Cursor(r, 0);
    let name = c.string().filter(|s| !s.is_empty())?;
    let number = c.u8().unwrap_or(0);
    let has_year = c.u8().unwrap_or(0) & 1 != 0;
    let year = c.u16().unwrap_or(0);
    let country = c.u8().unwrap_or(0);
    Some(Team { name, number, has_year, year, country })
}

struct Cursor<'a>(&'a [u8], usize);

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let v = self.0.get(self.1..self.1.checked_add(n)?)?;
        self.1 += n;
        Some(v)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|v| u16::from_le_bytes([v[0], v[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|v| u32::from_le_bytes(v.try_into().unwrap()))
    }
    fn i32(&mut self) -> Option<i32> {
        self.take(4).map(|v| i32::from_le_bytes(v.try_into().unwrap()))
    }
    fn f32(&mut self) -> Option<f32> {
        self.take(4).map(|v| f32::from_le_bytes(v.try_into().unwrap()))
    }
    fn text(&mut self) -> Option<Cow<'a, str>> {
        let n = usize::try_from(self.i32()?).ok()?;
        self.take(n).map(String::from_utf8_lossy)
    }
    fn string(&mut self) -> Option<String> {
        self.text().map(Cow::into_owned)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_string(s: &str) -> Vec<u8> {
        let mut v = (s.len() as i32).to_le_bytes().to_vec();
        v.extend_from_slice(s.as_bytes());
        v
    }

    #[test]
    fn borrowed_names_preserve_unicode_lossy_and_unmapped_semantics() {
        // Two types of 64-byte interleaved containers, 3 IDs each.
        let mut bytes = vec![0u8; 64 + 128 * 3];
        bytes[..4].copy_from_slice(&64i32.to_le_bytes());
        bytes[4..8].copy_from_slice(&2i32.to_le_bytes());
        for i in 0..2 {
            let at = 8 + 20 * i;
            bytes[at..at + 4].copy_from_slice(&64i32.to_le_bytes());
            bytes[at + 4..at + 12].copy_from_slice(&3i64.to_le_bytes());
        }
        fn put(bytes: &mut [u8], offset: usize, payload: &[u8]) {
            bytes[offset..offset + 4].copy_from_slice(&(payload.len() as i32).to_le_bytes());
            bytes[offset + 4..offset + 4 + payload.len()].copy_from_slice(payload);
        }
        let mut player = encode_string("Юрьев");
        player.extend_from_slice(&encode_string("Éric"));
        put(&mut bytes, 64, &player);
        let mut tournament = encode_string("ישראל");
        tournament.extend_from_slice(&encode_string("大会"));
        tournament.extend_from_slice(&20260101i32.to_le_bytes());
        put(&mut bytes, 128, &tournament);
        let mut invalid = vec![1, 0, 0, 0, 0xff];
        invalid.extend_from_slice(&encode_string("A"));
        put(&mut bytes, 192, &invalid);
        // Malformed string length and missing tournament date.
        put(&mut bytes, 320, &[255, 255, 255, 127]);
        put(&mut bytes, 256, &encode_string("bad"));
        let temp = cbvault_fixtures::TempDb::create("native_borrowed_entity_names");
        let path = temp.write(".2lid", &bytes);
        let mapped = Entities::open(&path).unwrap();
        let unmapped = Entities::new(DbFile::open_unmapped(path).unwrap()).unwrap();
        for e in [&mapped, &unmapped] {
            let (last, first) = e.player_name(0).unwrap().unwrap();
            assert_eq!((last.as_ref(), first.as_ref()), ("Юрьев", "Éric"));
            let (title, place) = e.tournament_name(0).unwrap().unwrap();
            assert_eq!((title.as_ref(), place.as_ref()), ("大会", "ישראל"));
            let (last, first) = e.player_name(1).unwrap().unwrap();
            assert_eq!((last.as_ref(), first.as_ref()), ("�", "A"));
            assert!(e.player_name(2).unwrap().is_none());
            assert!(e.player_name(-1).unwrap().is_none());
            assert!(e.player_name(i64::MAX).unwrap().is_none());
            assert!(e.tournament_name(1).unwrap().is_none());
            let old = e.player(0).unwrap().unwrap();
            assert_eq!((old.last.as_str(), old.first.as_str()), ("Юрьев", "Éric"));
        }
        // Compare the reusable scratch APIs against the original owned
        // APIs, repeatedly crossing malformed slots and valid Unicode.
        for e in [&mapped, &unmapped] {
            let mut scratch = Vec::new();
            for _ in 0..4 {
                for id in [0, 1, 2, -1, i64::MAX, 0] {
                    assert_eq!(e.player_name_into(id, &mut scratch).unwrap(), e.player_name(id).unwrap());
                    assert_eq!(e.tournament_name_into(id, &mut scratch).unwrap(), e.tournament_name(id).unwrap());
                    assert_eq!(e.source_name_into(id, &mut scratch).unwrap(), e.source_name(id).unwrap());
                }
            }
            if !e.is_mapped() {
                let (a, b) = e.player_name_into(0, &mut scratch).unwrap().unwrap();
                assert!(matches!(a, Cow::Borrowed(_)) && matches!(b, Cow::Borrowed(_)));
            }
        }
        assert!(matches!(unmapped.player_name(0).unwrap().unwrap().0, Cow::Owned(_)));
        if mapped.file.as_slice().is_some() {
            assert!(matches!(mapped.player_name(0).unwrap().unwrap().0, Cow::Borrowed(_)));
            assert!(matches!(mapped.player_name(1).unwrap().unwrap().0, Cow::Owned(_)));
        }
    }

    #[test]
    fn six_type_layout_teams_and_deleted_sentinels() {
        // Real 6-type .2lid container layout:
        // 0=PLAYER, 1=TOURNAMENT, 2=SOURCE, 3=RESERVED(0), 4=TEAM, 5=GAME_TAG
        const SZ: usize = 64;
        const BSIZE: usize = SZ * 5;
        let header_size = 184usize;
        let count = 3i64;
        let mut bytes = vec![0u8; header_size + BSIZE * count as usize];
        bytes[..4].copy_from_slice(&(header_size as i32).to_be_bytes());
        bytes[4..8].copy_from_slice(&6i32.to_be_bytes());
        for (i, &sz) in [SZ, SZ, SZ, 0, SZ, SZ].iter().enumerate() {
            let at = 8 + 20 * i;
            let c = if i == RESERVED { 0 } else { count };
            let first_del = if i == TEAM { 1i64 } else { -1i64 };
            bytes[at..at + 4].copy_from_slice(&(sz as i32).to_be_bytes());
            bytes[at + 4..at + 12].copy_from_slice(&c.to_be_bytes());
            bytes[at + 12..at + 20].copy_from_slice(&first_del.to_be_bytes());
        }
        let put = |buf: &mut [u8], typ: usize, id: usize, payload: &[u8]| {
            let slot_off = match typ {
                0 => 0,
                1 => SZ,
                2 => SZ * 2,
                4 => SZ * 3,
                5 => SZ * 4,
                _ => unreachable!(),
            };
            let o = header_size + id * BSIZE + slot_off;
            buf[o..o + 4].copy_from_slice(&(payload.len() as i32).to_le_bytes());
            buf[o + 4..o + 4 + payload.len()].copy_from_slice(payload);
        };
        let mut del_payload = DEL_MAGIC.to_vec();
        del_payload.extend_from_slice(&(-1i64).to_le_bytes());
        assert_eq!(del_payload.len(), DEL_PAYLOAD_LEN);

        // ID 0: live source vs live tag vs live team (proves SOURCE=2 and GAME_TAG=5 do not collide).
        let mut src0 = encode_string("MegaSource");
        src0.extend_from_slice(&encode_string("Publisher"));
        src0.extend_from_slice(&[0u8; 12]);
        put(&mut bytes, SOURCE, 0, &src0);

        let mut team0 = encode_string("SC Bayern München");
        team0.extend_from_slice(&0u16.to_le_bytes());
        team0.extend_from_slice(&2025u16.to_le_bytes());
        team0.push(53);
        put(&mut bytes, TEAM, 0, &team0);

        let mut tag0 = 1i32.to_le_bytes().to_vec();
        tag0.extend_from_slice(&0i32.to_le_bytes());
        tag0.extend_from_slice(&encode_string("King's Gambit Anthology"));
        put(&mut bytes, GAME_TAG, 0, &tag0);

        // ID 1: deleted sentinel across SOURCE, TEAM, GAME_TAG, PLAYER.
        put(&mut bytes, PLAYER, 1, &del_payload);
        put(&mut bytes, SOURCE, 1, &del_payload);
        put(&mut bytes, TEAM, 1, &del_payload);
        put(&mut bytes, GAME_TAG, 1, &del_payload);

        // ID 2: live second team & blank team (empty string name).
        let mut team2 = encode_string("מועדון ת״א");
        team2.extend_from_slice(&[0u8; 5]);
        put(&mut bytes, TEAM, 2, &team2);

        let mut p0 = encode_string("Kahn");
        p0.extend_from_slice(&encode_string("Victor"));
        put(&mut bytes, PLAYER, 0, &p0);

        let temp = cbvault_fixtures::TempDb::create("native_six_type_teams_and_deleted");
        let path = temp.write(".2lid", &bytes);
        let mapped = Entities::open(&path).unwrap();
        let unmapped = Entities::new(DbFile::open_unmapped(path).unwrap()).unwrap();
        for e in [&mapped, &unmapped] {
            assert_eq!(e.counts(), [3, 3, 3, 3]);
            assert_eq!(e.team_count(), 3);
            assert_eq!(e.source(0).unwrap().as_deref(), Some("MegaSource"));
            assert_eq!(e.title(0).unwrap().as_deref(), Some("King's Gambit Anthology"));
            assert_eq!(e.team(0).unwrap().as_deref(), Some("SC Bayern München"));
            assert_eq!(e.team_name(2).unwrap().as_deref(), Some("מועדון ת״א"));

            // Deleted sentinels return None across raw, typed decode, and visit_names.
            for typ in [PLAYER, SOURCE, TEAM, GAME_TAG] {
                assert_eq!(e.raw(typ, 1).unwrap(), None);
                assert_eq!(e.raw_within(typ, 1, 20).unwrap(), None);
            }
            assert_eq!(e.player_name(1).unwrap(), None);
            assert_eq!(e.source_name(1).unwrap(), None);
            assert_eq!(e.team_name(1).unwrap(), None);
            assert_eq!(e.title(1).unwrap(), None);
            assert_eq!(e.title(2).unwrap(), None);
            assert!(e.title(3).is_err());

            let mut scratch = Vec::new();
            for id in [0, 1, 2, 0, -1, i64::MAX] {
                assert_eq!(e.source_name_into(id, &mut scratch).unwrap(), e.source_name(id).unwrap());
                assert_eq!(e.player_name_into(id, &mut scratch).unwrap(), e.player_name(id).unwrap());
            }

            let mut teams = Vec::new();
            e.visit_names(TEAM, |id, name, extra| {
                assert!(extra.is_empty());
                teams.push((id, name.to_owned()));
                Ok(())
            })
            .unwrap();
            assert_eq!(teams, vec![(0, "SC Bayern München".into()), (2, "מועדון ת״א".into())]);
        }
        if mapped.file.as_slice().is_some() {
            assert!(matches!(mapped.team_name(0).unwrap().unwrap(), Cow::Borrowed(_)));
            assert!(matches!(mapped.source_name(0).unwrap().unwrap(), Cow::Borrowed(_)));
        }
        assert!(matches!(unmapped.team_name(0).unwrap().unwrap(), Cow::Owned(_)));
    }

    #[test]
    fn decode_player_and_tournament() {
        let mut player_rec = encode_string("Carlsen");
        player_rec.extend_from_slice(&encode_string("Magnus"));

        let p = player_of(&player_rec).unwrap();
        assert_eq!(p.last, "Carlsen");
        assert_eq!(p.first, "Magnus");
        assert_eq!(p.pgn(), "Carlsen, Magnus");

        let mut tour_rec = encode_string("Wijk aan Zee");
        tour_rec.extend_from_slice(&encode_string("Tata Steel"));
        tour_rec.extend_from_slice(&20230115i32.to_le_bytes());

        let t = tournament_of(&tour_rec).unwrap();
        assert_eq!(t.place, "Wijk aan Zee");
        assert_eq!(t.title, "Tata Steel");
        assert_eq!(t.start, Date(20230115));
    }
}
