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

/// The ids of `table` whose two folded fields satisfy `keep`. A one-field
/// table hands an empty second field.
pub(crate) fn ids_where(db: &Database, table: Table, mut keep: impl FnMut(&str, &str) -> bool) -> Result<EntityIdSet> {
    let [ids] = ids_where_each(db, table, |a, b| [keep(a, b)])?;
    Ok(ids)
}

/// [`ids_where`] for `N` criteria at once, in one pass over the namebase: a
/// `.2lid` interleaves every table, so a pass over its players reads the
/// whole file, and the White line, the Black line and "any text" share it.
pub(crate) fn ids_where_each<const N: usize>(
    db: &Database,
    table: Table,
    mut keep: impl FnMut(&str, &str) -> [bool; N],
) -> Result<[EntityIdSet; N]> {
    let mut ids: [Vec<i64>; N] = std::array::from_fn(|_| Vec::new());
    let mut last = String::new();
    let mut first = String::new();
    let mut test = |id: i64, a: &str, b: &str| {
        last.clear();
        first.clear();
        fold_into(a, &mut last);
        fold_into(b, &mut first);
        for (set, hit) in ids.iter_mut().zip(keep(&last, &first)) {
            if hit {
                set.push(id);
            }
        }
    };
    match db.entity_source().as_twocbh() {
        Some(entities) => each_twocbh(entities, table, &mut test)?,
        None => {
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
                .for_each(entity, |id, name| {
                    let last = name.decode_last(&mut a);
                    let first = name.decode_first(&mut b);
                    test(i64::from(id), last, first);
                })?;
        }
    }
    Ok(ids.map(EntityIdSet::from_ids))
}

/// Use the canonical reader, including sparse/deleted slots and signed IDs.
fn each_twocbh(entities: &twocbh::Entities, table: Table, f: &mut impl FnMut(i64, &str, &str)) -> Result<()> {
    let typ = match table {
        Table::Player | Table::Annotator => twocbh::entities::PLAYER,
        Table::Tournament => twocbh::entities::TOURNAMENT,
        Table::Source => twocbh::entities::SOURCE,
    };
    entities.visit_names(typ, |id, a, b| {
        f(id, a, b);
        Ok(())
    })
}

/// Runs `read` over `0..count` in batches until it stops advancing. `read`
/// gets the ids still wanted, a scratch buffer, and the id of the next record
/// it hands its callback, which the callback advances.
fn batched(count: i64, mut read: impl FnMut(std::ops::Range<i64>, &mut [u8], &mut i64) -> Result<u64>) -> Result<()> {
    let mut buf = vec![0u8; BATCH_BYTES];
    let mut at = 0i64;
    while at < count {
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
pub(crate) fn tournaments_with(db: &Database, want: super::TimeControl) -> Result<Option<EntityIdSet>> {
    let Some(entities) = db.entity_source().as_twocbh() else { return Ok(None) };
    let count = entities.stored_count(twocbh::entities::TOURNAMENT);
    let mut ids = Vec::new();
    batched(count, |range, buf, at| {
        entities.read_tournaments_within(range, buf, usize::MAX, &mut |t: Option<Tournament>| {
            if let Some(t) = t
                && want.matches(&t)
            {
                ids.push(*at);
            }
            *at += 1;
            Ok::<(), Error>(())
        })
    })?;
    Ok(Some(EntityIdSet::from_ids(ids)))
}
