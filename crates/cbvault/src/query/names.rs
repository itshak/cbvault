//! Typed names to entity ids, once per query.
//!
//! ADR-007 §2: a free-text predicate walks the namebase once and marks the ids
//! whose name matches, and the scan then compares integers. This module is
//! that walk, for both generations, through the public readers only: the
//! classic `Entities::for_each` and the `.2lid` batch readers.

use cbvault_format::cbh::Entity;
use cbvault_format::cbh::bytes::NameBuf;
use cbvault_format::error::{Error, Result};
use cbvault_format::game::Tournament;
use cbvault_format::twocbh;

use super::text::fold_into;
use crate::bridge::{Database, EntityIdSet};

/// The namebase a name is looked up in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Table {
    /// Players: last name and forename.
    Player,
    /// Tournaments: title and place.
    Tournament,
    /// Annotators: one field.
    Annotator,
    /// Sources: one field.
    Source,
}

/// Bytes read per batch from `.2lid`.
const BATCH_BYTES: usize = 256 << 10;

/// Lazily built compact, folded field cache. A cancelled build is never
/// published. No mutex is held while reading the source, so independent
/// queries can cancel without waiting for another query's build.
#[derive(Debug, Default)]
pub(crate) struct NameCache {
    tables: [std::sync::OnceLock<FoldedTable>; 4],
    tournament_flags: std::sync::OnceLock<std::collections::BTreeMap<i64, u8>>,
}

#[derive(Debug, Default)]
pub(crate) struct FoldedTable {
    text: String,
    // ID, first-field start, second-field start, end. No per-name heap allocation.
    rows: Vec<(i64, usize, usize, usize)>,
}

impl FoldedTable {
    /// Physical name enumeration is ordered in both formats. A missing
    /// cache row is not proof of a successfully decoded empty 2CBH name.
    pub(crate) fn fields(&self, id: i64) -> Option<(&str, &str)> {
        let (_, start, mid, end) = self.rows[self.rows.binary_search_by_key(&id, |r| r.0).ok()?];
        Some((&self.text[start..mid], &self.text[mid..end]))
    }

    fn push(&mut self, id: i64, a: &str, b: &str) {
        let start = self.text.len();
        fold_into(a, &mut self.text);
        let mid = self.text.len();
        fold_into(b, &mut self.text);
        self.rows.push((id, start, mid, self.text.len()));
    }
}

pub(crate) fn cached<'a>(
    db: &'a Database,
    table: Table,
    cancelled: &impl Fn() -> bool,
) -> super::QueryResult<&'a FoldedTable> {
    let table =
        if table == Table::Annotator && db.entity_source().as_twocbh().is_some() { Table::Player } else { table };
    let slot = &db.query_names.tables[table as usize];
    if cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    if let Some(value) = slot.get() {
        return Ok(value);
    }
    let mut data = FoldedTable::default();
    let complete = if let Some(entities) = db.entity_source().as_twocbh() {
        let typ = match table {
            Table::Player | Table::Annotator => twocbh::entities::PLAYER,
            Table::Tournament => twocbh::entities::TOURNAMENT,
            Table::Source => twocbh::entities::SOURCE,
        };
        entities.visit_names_until(typ, cancelled, |id, a, b| {
            data.push(id, a, b);
            Ok(())
        })?
    } else {
        let entity = match table {
            Table::Player => Entity::Player,
            Table::Tournament => Entity::Tournament,
            Table::Annotator => Entity::Annotator,
            Table::Source => Entity::Source,
        };
        let (mut a, mut b) = (NameBuf::new(), NameBuf::new());
        db.entity_source()
            .as_classic()
            .ok_or_else(|| Error::corrupt(db.base(), 0, "missing classic entity store"))?
            .wire()
            .visit_names_until(entity, cancelled, |id, last, first| {
                a.set(last);
                b.set(first);
                data.push(i64::from(id), a.as_str(), b.as_str());
                Ok(())
            })?
    };
    if !complete || cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let _ = slot.set(data);
    Ok(slot.get().expect("cache initialized"))
}

/// The IDs whose folded fields satisfy a predicate.
pub(crate) fn ids_where(
    db: &Database,
    table: Table,
    cancelled: &impl Fn() -> bool,
    mut keep: impl FnMut(&str, &str) -> bool,
) -> super::QueryResult<EntityIdSet> {
    let [ids] = ids_where_each(db, table, cancelled, |a, b| [keep(a, b)])?;
    Ok(ids)
}

/// Evaluate several criteria in one pass over the cached fields.
pub(crate) fn ids_where_each<const N: usize>(
    db: &Database,
    table: Table,
    cancelled: &impl Fn() -> bool,
    mut keep: impl FnMut(&str, &str) -> [bool; N],
) -> super::QueryResult<[EntityIdSet; N]> {
    let data = cached(db, table, cancelled)?;
    let mut ids: [Vec<i64>; N] = std::array::from_fn(|_| Vec::new());
    for (i, &(id, start, mid, end)) in data.rows.iter().enumerate() {
        if i.is_multiple_of(256) && cancelled() {
            return Err(super::QueryError::Cancelled);
        }
        for (set, hit) in ids.iter_mut().zip(keep(&data.text[start..mid], &data.text[mid..end])) {
            if hit {
                set.push(id);
            }
        }
    }
    if cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    Ok(ids.map(EntityIdSet::from_ids))
}

/// Runs `read` over `0..count` in batches until it stops advancing. `read`
/// gets the ids still wanted, a scratch buffer, and the id of the next record
/// it hands its callback, which the callback advances.
fn batched(
    count: i64,
    cancelled: &impl Fn() -> bool,
    mut read: impl FnMut(std::ops::Range<i64>, &mut [u8], &mut i64) -> Result<u64>,
) -> super::QueryResult<()> {
    let mut buf = vec![0u8; BATCH_BYTES];
    let mut at = 0i64;
    while at < count {
        if cancelled() {
            return Err(super::QueryError::Cancelled);
        }
        let mut next = at;
        let n = read(at..count, &mut buf, &mut next)?;
        if n == 0 {
            break;
        }
        at = at.saturating_add(i64::try_from(n).unwrap_or(i64::MAX));
    }
    Ok(())
}

/// The ids of the tournaments whose time control is `want`, from the event
/// type byte. Only 2CBH decodes that byte; the classic `.cbt` keeps a type
/// byte this reader does not yet know, so a classic database answers `None`.
pub(crate) fn tournaments_with(
    db: &Database,
    want: super::TimeControl,
    cancelled: &impl Fn() -> bool,
) -> super::QueryResult<Option<EntityIdSet>> {
    let Some(entities) = db.entity_source().as_twocbh() else { return Ok(None) };
    let count = entities.stored_count(twocbh::entities::TOURNAMENT);
    let mut ids = Vec::new();
    batched(count, cancelled, |range, buf, at| {
        entities.read_tournaments_within(range, buf, usize::MAX, &mut |t: Option<Tournament>| {
            if let Some(t) = t
                && match want {
                    super::TimeControl::Classical => !(t.is_blitz() || t.is_rapid() || t.is_correspondence()),
                    super::TimeControl::Rapid => t.is_rapid(),
                    super::TimeControl::Blitz => t.is_blitz(),
                    super::TimeControl::Correspondence => t.is_correspondence(),
                }
            {
                ids.push(*at);
            }
            *at += 1;
            Ok::<(), Error>(())
        })
    })?;
    Ok(Some(EntityIdSet::from_ids(ids)))
}

/// Read native event flags only for a query that references time control.
/// Missing slots remain distinct from decoded flags of zero.
pub(crate) fn tournament_flags<'a>(
    db: &'a Database,
    cancelled: &impl Fn() -> bool,
) -> super::QueryResult<&'a std::collections::BTreeMap<i64, u8>> {
    let Some(entities) = db.entity_source().as_twocbh() else {
        return Err(super::QueryError::Unsupported("classic time control"));
    };
    if cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    let slot = &db.query_names.tournament_flags;
    if let Some(flags) = slot.get() {
        return Ok(flags);
    }
    let count = entities.stored_count(twocbh::entities::TOURNAMENT);
    let mut flags = std::collections::BTreeMap::new();
    batched(count, cancelled, |range, buf, at| {
        entities.read_tournaments_within(range, buf, usize::MAX, &mut |t: Option<Tournament>| {
            if let Some(t) = t {
                flags.insert(*at, t.event_type);
            }
            *at += 1;
            Ok::<(), Error>(())
        })
    })?;
    if cancelled() {
        return Err(super::QueryError::Cancelled);
    }
    Ok(slot.get_or_init(|| flags))
}
