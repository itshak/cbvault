//! The namebases as the conversion and search paths need them: entity names by
//! id and decoded reverse lookup over the shared format parser.
//!
//! Borrowed access uses mapped bytes. Callback access and sorted-key
//! lookup also work with bounded positioned reads. Higher-level entity
//! names retain owned bytes only where their lifetime requires it.
//!
//! Classic tree links are not a reliable search index: real tournament
//! namebases contain ordering violations that hide valid records. Reverse
//! lookup scans physical records once, skips deleted/blank records and builds
//! a compact sorted UTF-8 key index. Native lookup uses the same index type.

use std::path::Path;
use std::sync::OnceLock;

use cbvault_format::cbh::Entity;
use cbvault_format::cbh::bytes::NameBuf;
use cbvault_format::error::{Error, Result};

/// Compact sorted UTF-8 index shared by classic and native entity readers.
#[derive(Clone, Copy, Debug)]
pub(super) struct KeyEntry<I> {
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
    let first = keys[o];
    if first < 255 {
        &keys[o + 1..o + 1 + first as usize]
    } else {
        let len = u32::from_le_bytes(keys[o + 1..o + 5].try_into().unwrap()) as usize;
        &keys[o + 5..o + 5 + len]
    }
}

// Big-endian zero-padded bytes preserve lexicographic ordering whenever
// the prefixes differ. Equal prefixes always fall back to the full key,
// including short keys, embedded NULs, and multi-byte UTF-8.
#[inline]
fn key_prefix(key: &[u8]) -> u64 {
    let mut prefix = [0; 8];
    let n = key.len().min(8);
    prefix[..n].copy_from_slice(&key[..n]);
    u64::from_be_bytes(prefix)
}

impl<I: Copy + Ord + Send + Sync + Into<i64>> KeyTable<I> {
    pub(super) fn with_capacity(count: usize, path: &Path) -> Result<Self> {
        let mut keys = Vec::new();
        let mut index = Vec::new();
        // Bound speculative preallocation cleanly for malformed headers while
        // avoiding repeated doublings on real databases.
        let capped = count.min(4_000_000);
        keys.try_reserve(capped.saturating_mul(12))
            .map_err(|_| Error::corrupt(path, 0, "entity key allocation failed"))?;
        index.try_reserve(capped).map_err(|_| Error::corrupt(path, 0, "entity index allocation failed"))?;
        Ok(Self { keys, index })
    }

    #[inline]
    pub(super) fn add(&mut self, id: I, key: &str, path: &Path) -> Result<()> {
        if key.is_empty() {
            return Ok(());
        }
        let Ok(offset) = u32::try_from(self.keys.len()) else {
            return Err(Error::corrupt(path, 0, "entity key arena exceeds u32 offsets"));
        };
        let hdr = if key.len() < 255 { 1 } else { 5 };
        let need = hdr + key.len();
        if self.keys.capacity() - self.keys.len() < need {
            self.keys.try_reserve(need).map_err(|_| Error::corrupt(path, 0, "entity key allocation failed"))?;
        }
        if self.index.len() == self.index.capacity() {
            self.index.try_reserve(1).map_err(|_| Error::corrupt(path, 0, "entity index allocation failed"))?;
        }
        if key.len() < 255 {
            self.keys.push(key.len() as u8);
        } else {
            let Ok(len) = u32::try_from(key.len()) else {
                return Err(Error::corrupt(path, 0, "entity key exceeds u32 length"));
            };
            self.keys.push(255);
            self.keys.extend_from_slice(&len.to_le_bytes());
        }
        self.keys.extend_from_slice(key.as_bytes());
        self.index.push(KeyEntry { offset, id });
        Ok(())
    }

    fn sort_indirect(&mut self) {
        use rayon::prelude::*;
        self.index.par_sort_unstable_by(|a, b| {
            get_key(&self.keys, a.offset).cmp(get_key(&self.keys, b.offset)).then_with(|| a.id.cmp(&b.id))
        });
    }

    pub(super) fn sort(&mut self) {
        // Large namebases pay for repeated random arena accesses during
        // sorting. Cache an order-preserving prefix only for the build;
        // the final index retains its original compact layout.
        if self.index.len() < 4096 {
            self.sort_indirect();
            return;
        }
        let mut decorated = Vec::new();
        if decorated.try_reserve_exact(self.index.len()).is_err() {
            self.sort_indirect();
            return;
        }
        decorated.extend(self.index.iter().map(|&entry| (key_prefix(get_key(&self.keys, entry.offset)), entry)));
        use rayon::prelude::*;
        decorated.par_sort_unstable_by(|(pa, a), (pb, b)| {
            pa.cmp(pb).then_with(|| {
                get_key(&self.keys, a.offset).cmp(get_key(&self.keys, b.offset)).then_with(|| a.id.cmp(&b.id))
            })
        });
        for (dest, (_, entry)) in self.index.iter_mut().zip(decorated) {
            *dest = entry;
        }
    }

    fn find_range(&self, query: &[u8], prefix: bool) -> &[KeyEntry<I>] {
        if query.is_empty() {
            return &[];
        }
        let start = self.index.partition_point(|e| get_key(&self.keys, e.offset) < query);
        let Some(first) = self.index.get(start) else { return &[] };
        let first_key = get_key(&self.keys, first.offset);
        if !prefix {
            if first_key != query {
                return &[];
            }
            if self.index.get(start + 1).is_none_or(|e| get_key(&self.keys, e.offset) != query) {
                return &self.index[start..start + 1];
            }
            let end = self.index[start + 1..].partition_point(|e| get_key(&self.keys, e.offset) == query) + start + 1;
            &self.index[start..end]
        } else {
            if !first_key.starts_with(query) {
                return &[];
            }
            if self.index.get(start + 1).is_none_or(|e| !get_key(&self.keys, e.offset).starts_with(query)) {
                return &self.index[start..start + 1];
            }
            let end = self.index[start + 1..].partition_point(|e| get_key(&self.keys, e.offset).starts_with(query))
                + start
                + 1;
            &self.index[start..end]
        }
    }

    pub(super) fn find_id_set(&self, query: &[u8], prefix: bool) -> super::EntityIdSet {
        let slice = self.find_range(query, prefix);
        if slice.is_empty() {
            return super::EntityIdSet::default();
        }
        let mut ids = Vec::with_capacity(slice.len());
        for e in slice {
            ids.push(e.id.into());
        }
        if prefix {
            ids.sort_unstable();
        }
        super::EntityIdSet::from_sorted_unique(ids)
    }

    #[cfg(test)]
    pub(super) fn find_all(&self, want: &[u8]) -> Vec<I> {
        self.find_range(want, false).iter().map(|e| e.id).collect()
    }

    #[cfg(test)]
    pub(super) fn find_prefix(&self, prefix: &[u8]) -> Vec<I> {
        self.find_range(prefix, true).iter().map(|e| e.id).collect()
    }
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
    codepage: cbvault_format::codepage::CodePage,
    /// The first field: a last name, a title, or the whole name.
    last: &'a [u8],
    /// The second field: a forename, a place, or empty.
    first: &'a [u8],
}

impl<'a> Name<'a> {
    /// The empty name, for an entity the database does not have: a caller then
    /// never has to decide what a missing name means.
    pub const fn blank() -> Name<'a> {
        Name { last: &[], first: &[], codepage: cbvault_format::codepage::CodePage::WESTERN }
    }

    /// A name of one field, for a record that holds one.
    pub const fn of(last: &'a [u8]) -> Name<'a> {
        Name { last, first: &[], codepage: cbvault_format::codepage::CodePage::WESTERN }
    }

    /// A name of two fields: a player's last name and forename, or a
    /// tournament's title and place.
    pub const fn pair(last: &'a [u8], first: &'a [u8]) -> Name<'a> {
        Name { last, first, codepage: cbvault_format::codepage::CodePage::WESTERN }
    }

    pub(super) fn with_codepage(mut self, page: cbvault_format::codepage::CodePage) -> Self {
        self.codepage = page;
        self
    }
    pub(super) fn codepage(&self) -> cbvault_format::codepage::CodePage {
        self.codepage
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
        buf.set_with_codepage(self.last, self.codepage);
        buf.as_str()
    }

    /// The second field decoded into `buf`, whose borrow the result keeps; the
    /// empty string for a single-field record.
    #[inline]
    pub fn decode_first<'b>(&self, buf: &'b mut NameBuf) -> &'b str {
        if self.first.is_empty() {
            return "";
        }
        buf.set_with_codepage(self.first, self.codepage);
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

/// Classic entities with lazy reverse indices over the single format parser.
#[derive(Debug)]
pub struct Entities {
    wire: cbvault_format::cbh::Entities,
    indices: [IndexCache; 5],
}

#[derive(Debug, Default)]
struct IndexCache {
    table: OnceLock<KeyTable<u32>>,
    build: std::sync::Mutex<()>,
}

impl Entities {
    /// Open the classic entity files.
    pub fn open(stem: &Path) -> Result<Self> {
        Self::open_with_mode(stem, cbvault_format::file::ReadMode::from_environment())
    }

    /// Open classic entities using the requested I/O mode.
    pub fn open_with_mode(stem: &Path, mode: cbvault_format::file::ReadMode) -> Result<Self> {
        Ok(Self::from_wire(cbvault_format::cbh::Entities::open_with_mode(stem, mode)?))
    }

    pub(crate) fn from_wire(wire: cbvault_format::cbh::Entities) -> Self {
        Self { wire, indices: std::array::from_fn(|_| IndexCache::default()) }
    }

    /// Shared format-level entity reader (including tournament dates).
    pub fn wire(&self) -> &cbvault_format::cbh::Entities {
        &self.wire
    }

    /// Counts of player, tournament, annotator and source slots.
    pub fn counts(&self) -> [u64; 4] {
        self.wire.counts()
    }

    /// Count of classic team slots.
    pub fn team_count(&self) -> u64 {
        self.wire.team_count()
    }

    /// Borrow a classic raw name (mapped mode).
    pub fn name(&self, entity: Entity, id: u32) -> Result<Option<Name<'_>>> {
        Ok(self.wire.name_fields(entity, id)?.map(|(a, b)| Name::pair(a, b).with_codepage(self.wire.codepage())))
    }

    pub(crate) fn name_is_mapped(&self, entity: Entity) -> bool {
        self.wire.name_is_mapped(entity)
    }

    /// Borrow a classic raw name for a callback in either mode.
    pub fn with_name<T>(&self, entity: Entity, id: u32, f: impl FnOnce(Option<Name<'_>>) -> T) -> Result<T> {
        self.wire
            .with_name_fields(entity, id, |n| f(n.map(|(a, b)| Name::pair(a, b).with_codepage(self.wire.codepage()))))
    }

    /// Enumerate nonblank names in physical ID order.
    pub fn for_each(&self, entity: Entity, mut f: impl FnMut(u32, Name<'_>)) -> Result<()> {
        self.wire.visit_names(entity, |id, a, b| {
            f(id, Name::pair(a, b).with_codepage(self.wire.codepage()));
            Ok(())
        })
    }

    fn table(&self, entity: Entity) -> Result<Option<&KeyTable<u32>>> {
        let Some(path) = self.wire.path(entity) else { return Ok(None) };
        let (slot, cap) = match entity {
            Entity::Player => (0, self.wire.counts()[0] as usize),
            Entity::Tournament => (1, self.wire.counts()[1] as usize),
            Entity::Annotator => (2, self.wire.counts()[2] as usize),
            Entity::Source => (3, self.wire.counts()[3] as usize),
            Entity::Team => (4, self.wire.team_count() as usize),
        };
        let cache = &self.indices[slot];
        if cache.table.get().is_none() {
            let _guard = cache.build.lock().unwrap_or_else(|e| e.into_inner());
            if cache.table.get().is_none() {
                let mut table = KeyTable::with_capacity(cap, path)?;
                let mut decoded = NameBuf::new();
                self.wire.visit_names(entity, |id, raw, _| {
                    if let Ok(key) = std::str::from_utf8(raw) {
                        table.add(id, key, path)
                    } else {
                        decoded.set_with_codepage(raw, self.wire.codepage());
                        table.add(id, decoded.as_str(), path)
                    }
                })?;
                table.sort();
                let _ = cache.table.set(table);
            }
        }
        Ok(Some(cache.table.get().expect("initialized")))
    }

    #[cfg(test)]
    pub(super) fn lookup(&self, entity: Entity, query: &str, prefix: bool) -> Result<Vec<u32>> {
        if query.is_empty() {
            return Ok(Vec::new());
        }
        let Some(table) = self.table(entity)? else { return Ok(Vec::new()) };
        Ok(if prefix { table.find_prefix(query.as_bytes()) } else { table.find_all(query.as_bytes()) })
    }

    pub(super) fn lookup_id_set(&self, entity: Entity, query: &str, prefix: bool) -> Result<super::EntityIdSet> {
        if query.is_empty() {
            return Ok(super::EntityIdSet::default());
        }
        let Some(table) = self.table(entity)? else { return Ok(super::EntityIdSet::default()) };
        Ok(table.find_id_set(query.as_bytes(), prefix))
    }

    #[cfg(test)]
    pub(crate) fn scan_all_players(&self, name: &str) -> Result<Vec<u32>> {
        let mut found = Vec::new();
        let mut buf = NameBuf::new();
        self.for_each(Entity::Player, |id, n| {
            if n.decode_last(&mut buf) == name {
                found.push(id);
            }
        })?;
        Ok(found)
    }

    /// Append a classic player's display name.
    pub fn player_text(&self, id: u32, buf: &mut String) -> Result<bool> {
        self.entity_text(Entity::Player, id, buf)
    }

    /// Append the entity's display name.
    pub fn entity_text(&self, entity: Entity, id: u32, buf: &mut String) -> Result<bool> {
        self.with_name(entity, id, |name| {
            let Some(name) = name else { return false };
            name.push_text(buf);
            true
        })
    }
}

#[cfg(test)]
mod prefix_sort_tests {
    use super::*;

    fn corpus(n: usize) -> KeyTable<u32> {
        let path = Path::new("synthetic-names");
        let mut table = KeyTable::with_capacity(n, path).unwrap();
        let mut seed = 123456789u64;
        let prefixes = [
            "Smith",
            "Smitha",
            "Schmidt",
            "Éric",
            "Érica",
            "Алекс",
            "李",
            "van der ",
            "MacDonald",
            "Macdonald",
            "a",
            "a\0",
            "a\0b",
            "abcdefgh",
            "abcdefghijk",
            "Z",
        ];
        for i in 0..n {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let prefix = prefixes[(seed >> 32) as usize % prefixes.len()];
            let key = match i % 17 {
                0 => prefix.to_owned(),
                1 => format!("{prefix}{}", "é".repeat(130)),
                _ => format!("{prefix}{:06}", (seed >> 19) % 200000),
            };
            table.add(i as u32, &key, path).unwrap();
        }
        table
    }

    fn check_order(a: &KeyTable<u32>, b: &KeyTable<u32>) {
        assert_eq!(a.index.len(), b.index.len());
        assert!(a.index.iter().zip(&b.index).all(|(x, y)| x.id == y.id && x.offset == y.offset));
        for q in ["a", "a\0", "a\0b", "abcdefgh", "Éric", "Алекс", "李", "Smith", "", "~absent~"] {
            for prefix in [false, true] {
                assert_eq!(a.find_id_set(q.as_bytes(), prefix), b.find_id_set(q.as_bytes(), prefix));
            }
        }
    }

    #[test]
    fn decorated_sort_matches_full_unicode_byte_order() {
        let mut a = corpus(16000);
        let mut b = KeyTable { keys: a.keys.clone(), index: a.index.clone() };
        a.sort_indirect();
        b.sort();
        check_order(&a, &b);
    }

    #[test]
    #[ignore = "explicit performance experiment"]
    fn paired_half_million_name_sort() {
        let table = corpus(500000);
        let mut samples = [Vec::new(), Vec::new()];
        for rep in 0..6 {
            let mut a = KeyTable { keys: table.keys.clone(), index: table.index.clone() };
            let mut b = KeyTable { keys: table.keys.clone(), index: table.index.clone() };
            for v in [rep % 2, 1 - rep % 2] {
                let started = std::time::Instant::now();
                if v == 0 {
                    a.sort_indirect()
                } else {
                    b.sort()
                }
                let secs = started.elapsed().as_secs_f64();
                if rep > 0 {
                    samples[v].push(secs);
                }
            }
            check_order(&a, &b);
        }
        for s in &mut samples {
            s.sort_by(f64::total_cmp);
        }
        println!(
            "{{\"entries\":500000,\"base_seconds\":{},\"head_seconds\":{},\"speedup\":{}}}",
            samples[0][2],
            samples[1][2],
            samples[0][2] / samples[1][2]
        );
    }
}
