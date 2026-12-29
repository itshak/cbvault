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
use crate::bridge::Database;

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
    pub(crate) snapshot: std::sync::OnceLock<chessdb::query::Snapshot>,
    tables: [std::sync::OnceLock<FoldedTable>; 4],
    tournament_flags: std::sync::OnceLock<std::collections::BTreeMap<i64, u8>>,
}

#[derive(Debug, Default)]
pub(crate) struct FoldedTable {
    text: String,
    // ID, first-field start, second-field start, end. No per-name heap allocation.
    rows: Vec<(i64, usize, usize, usize)>,
    // Optional 1-based dense row lookup (`0` = absent) when IDs are dense and non-negative.
    dense: Vec<u32>,
}

/// Which projected text part of a two-field entity row a predicate inspects.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EntityPart {
    First,
    Second,
    Combined,
}

/// Pre-evaluated 2-bit entity predicate over a [`FoldedTable`].
/// Evaluates once per distinct entity row instead of formatting/matching once per game.
pub(crate) struct EntityTruthMap<'a> {
    table: &'a FoldedTable,
    part: EntityPart,
    packed2: Vec<u64>,
    dense_len: usize,
    sparse_needle: Option<chessdb::text::Needle>,
    missing_truth: chessdb::query::Truth,
    present_yes: chessdb::query::Truth,
    undecodable_msg: &'static str,
    twocbh: bool,
}

impl FoldedTable {
    /// Physical name enumeration is ordered in both formats. A missing
    /// cache row is not proof of a successfully decoded empty 2CBH name.
    #[inline]
    pub(crate) fn fields(&self, id: i64) -> Option<(&str, &str)> {
        let row_idx = if !self.dense.is_empty() {
            let u = usize::try_from(id).ok()?;
            let slot = *self.dense.get(u)?;
            (slot as usize).checked_sub(1)?
        } else {
            self.rows.binary_search_by_key(&id, |r| r.0).ok()?
        };
        let (_, start, mid, end) = self.rows[row_idx];
        Some((&self.text[start..mid], &self.text[mid..end]))
    }

    fn push(&mut self, id: i64, a: &str, b: &str) {
        let start = self.text.len();
        fold_into(a, &mut self.text);
        let mid = self.text.len();
        fold_into(b, &mut self.text);
        self.rows.push((id, start, mid, self.text.len()));
    }

    fn seal(&mut self) {
        let (Some(&(min_id, ..)), Some(&(max_id, ..))) = (self.rows.first(), self.rows.last()) else {
            return;
        };
        if min_id < 0 || max_id < 0 || self.rows.len() >= u32::MAX as usize {
            return;
        }
        let Ok(max_idx) = usize::try_from(max_id) else {
            return;
        };
        let Some(dense_len) = max_idx.checked_add(1) else {
            return;
        };
        if dense_len <= 16_777_216
            && dense_len <= self.rows.len().saturating_mul(4).saturating_add(65)
            && self.rows.windows(2).all(|w| w[0].0 < w[1].0)
        {
            let mut dense = vec![0u32; dense_len];
            for (i, &(id, ..)) in self.rows.iter().enumerate() {
                dense[id as usize] = (i as u32) + 1;
            }
            self.dense = dense;
        }
    }

    pub(crate) fn compile_text<'a>(
        &'a self,
        part: EntityPart,
        needle: chessdb::text::Needle,
        twocbh: bool,
    ) -> EntityTruthMap<'a> {
        use chessdb::query::Truth;
        let dense_len = self.dense.len();
        let mut packed2 = Vec::new();
        if dense_len > 0 {
            packed2.resize(dense_len.div_ceil(32), 0u64);
            let mut combined = String::new();
            for &(id, start, mid, end) in &self.rows {
                let a = &self.text[start..mid];
                let b = &self.text[mid..end];
                let code = match eval_row_text(part, a, b, &needle, &mut combined) {
                    None => 1u64,
                    Some(false) => 2u64,
                    Some(true) => 3u64,
                };
                let u = id as usize;
                packed2[u >> 5] |= code << ((u & 31) << 1);
            }
        }
        EntityTruthMap {
            table: self,
            part,
            packed2,
            dense_len,
            sparse_needle: (dense_len == 0).then_some(needle),
            missing_truth: Truth::Unknown,
            present_yes: Truth::Yes,
            undecodable_msg: "metadata field",
            twocbh,
        }
    }

    pub(crate) fn compile_presence<'a>(
        &'a self,
        part: EntityPart,
        want_present: bool,
        twocbh: bool,
    ) -> EntityTruthMap<'a> {
        use chessdb::query::Truth;
        let dense_len = self.dense.len();
        let mut packed2 = Vec::new();
        if dense_len > 0 {
            packed2.resize(dense_len.div_ceil(32), 0u64);
            for &(id, start, mid, end) in &self.rows {
                let a = &self.text[start..mid];
                let b = &self.text[mid..end];
                let non_empty = match part {
                    EntityPart::First => !a.is_empty(),
                    EntityPart::Second => !b.is_empty(),
                    EntityPart::Combined => !a.is_empty() || !b.is_empty(),
                };
                let code = if non_empty { 3u64 } else { 1u64 };
                let u = id as usize;
                packed2[u >> 5] |= code << ((u & 31) << 1);
            }
        }
        EntityTruthMap {
            table: self,
            part,
            packed2,
            dense_len,
            sparse_needle: None,
            missing_truth: Truth::known(!want_present),
            present_yes: Truth::known(want_present),
            undecodable_msg: "metadata presence",
            twocbh,
        }
    }
}

#[inline]
fn eval_row_text(
    part: EntityPart,
    a: &str,
    b: &str,
    needle: &chessdb::text::Needle,
    combined: &mut String,
) -> Option<bool> {
    match part {
        EntityPart::First => (!a.is_empty()).then(|| needle.matches_folded(a)),
        EntityPart::Second => (!b.is_empty()).then(|| needle.matches_folded(b)),
        EntityPart::Combined => {
            if a.is_empty() && b.is_empty() {
                None
            } else if b.is_empty() {
                Some(needle.matches_folded(a))
            } else if a.is_empty() {
                Some(needle.matches_folded(b))
            } else {
                combined.clear();
                combined.reserve(a.len() + b.len() + 2);
                combined.push_str(a);
                combined.push_str(", ");
                combined.push_str(b);
                Some(needle.matches_folded(combined))
            }
        }
    }
}

impl EntityTruthMap<'_> {
    #[inline]
    pub(crate) fn evaluate(&self, id: i64) -> chessdb::query::Result<chessdb::query::Truth> {
        use chessdb::query::{QueryError, Truth};
        if id < 0 {
            return Ok(self.missing_truth);
        }
        if self.dense_len > 0 {
            let code = match usize::try_from(id).ok().filter(|&u| u < self.dense_len) {
                Some(u) => (self.packed2[u >> 5] >> ((u & 31) << 1)) & 3,
                None => 0,
            };
            return match code {
                3 => Ok(self.present_yes),
                2 => Ok(Truth::No),
                1 => Ok(self.missing_truth),
                _ => {
                    if self.twocbh {
                        Err(QueryError::Undecodable(self.undecodable_msg))
                    } else {
                        Ok(self.missing_truth)
                    }
                }
            };
        }
        let Some((a, b)) = self.table.fields(id) else {
            return if self.twocbh {
                Err(QueryError::Undecodable(self.undecodable_msg))
            } else {
                Ok(self.missing_truth)
            };
        };
        if let Some(needle) = &self.sparse_needle {
            let mut combined = String::new();
            Ok(match eval_row_text(self.part, a, b, needle, &mut combined) {
                None => self.missing_truth,
                Some(true) => self.present_yes,
                Some(false) => Truth::No,
            })
        } else {
            let non_empty = match self.part {
                EntityPart::First => !a.is_empty(),
                EntityPart::Second => !b.is_empty(),
                EntityPart::Combined => !a.is_empty() || !b.is_empty(),
            };
            Ok(if non_empty { self.present_yes } else { self.missing_truth })
        }
    }
}

pub(crate) fn cached<'a>(
    db: &'a Database,
    table: Table,
    cancelled: &impl Fn() -> bool,
) -> super::native::Result<&'a FoldedTable> {
    let table =
        if table == Table::Annotator && db.entity_source().as_twocbh().is_some() { Table::Player } else { table };
    let slot = &db.query_names.tables[table as usize];
    if cancelled() {
        return Err(chessdb::query::QueryError::Cancelled.into());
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
                a.set_with_codepage(last, db.legacy_codepage());
                b.set_with_codepage(first, db.legacy_codepage());
                data.push(i64::from(id), a.as_str(), b.as_str());
                Ok(())
            })?
    };
    if !complete || cancelled() {
        return Err(chessdb::query::QueryError::Cancelled.into());
    }
    data.seal();
    let _ = slot.set(data);
    Ok(slot.get().expect("cache initialized"))
}

/// Runs `read` over `0..count` in batches until it stops advancing. `read`
/// gets the ids still wanted, a scratch buffer, and the id of the next record
/// it hands its callback, which the callback advances.
fn batched(
    count: i64,
    cancelled: &impl Fn() -> bool,
    mut read: impl FnMut(std::ops::Range<i64>, &mut [u8], &mut i64) -> Result<u64>,
) -> super::native::Result<()> {
    let mut buf = vec![0u8; BATCH_BYTES];
    let mut at = 0i64;
    while at < count {
        if cancelled() {
            return Err(chessdb::query::QueryError::Cancelled.into());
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

/// Read native event flags only for a query that references time control.
/// Missing slots remain distinct from decoded flags of zero.
pub(crate) fn tournament_flags<'a>(
    db: &'a Database,
    cancelled: &impl Fn() -> bool,
) -> super::native::Result<&'a std::collections::BTreeMap<i64, u8>> {
    let Some(entities) = db.entity_source().as_twocbh() else {
        return Err(chessdb::query::QueryError::Unsupported("classic time control").into());
    };
    if cancelled() {
        return Err(chessdb::query::QueryError::Cancelled.into());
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
        return Err(chessdb::query::QueryError::Cancelled.into());
    }
    Ok(slot.get_or_init(|| flags))
}
