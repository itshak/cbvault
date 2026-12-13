//! Borrowed native annotation facts, independent of moves and PGN decoding.
use super::{Database, Error, GameHeaderRef, Generation, Result, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
use cbvault_format::game::{
    RecordKind,
    annotations::{Annotation, Kind},
};
use chessdb::query as q;
use gigachess::Board;

/// Native attachment identity, before resolving the move tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationAttachment {
    /// Annotation on the entire record.
    Record,
    /// Raw zero-based attachment coordinate, not a mainline ply.
    /// Classic uses stored replay order; 2CBH uses PGN emission order.
    /// The variant name is retained for source compatibility.
    StoredMove(u32),
}

/// A fact borrowed from the selected database and reusable read buffer.
#[derive(Clone, Copy, Debug)]
pub struct AnnotationFact<'a> {
    /// Physical record ID.
    pub game: u32,
    /// Native file generation.
    pub generation: Generation,
    /// Resolved annotation frame offset in the source file.
    pub record_offset: u64,
    /// Offset within classic frame or modern frame content, respectively.
    pub item_offset: u32,
    /// Native attachment identity.
    pub attachment: AnnotationAttachment,
    /// Decoded kind and borrowed payload; unknown classic kinds remain raw.
    pub annotation: Annotation<'a>,
}
impl AnnotationFact<'_> {
    /// Existing decoder kind, not a ChessBase search-box classification.
    pub fn kind(&self) -> Kind {
        self.annotation.kind()
    }
}

/// Successful annotation-only read outcome; decode failures are errors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnnotationRead {
    /// The resolved header has no annotation pointer.
    Absent,
    /// A referenced record was read completely, possibly empty.
    Present(u32),
}

/// A resolved move attachment in canonical variation-path coordinates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedAnnotationMove {
    /// Alternating branch anchor and alternative ordinal; empty for mainline.
    pub variation: Vec<u32>,
    /// Zero-based move index within the selected line.
    pub local_index: u32,
    /// One-based ply relative to the record start, including branch prefixes.
    pub ply: u32,
    /// Native stored move index.
    pub stored_index: u32,
    /// Native moves2 word.
    pub word: u16,
}

fn attachment(position: i32) -> Option<AnnotationAttachment> {
    match position {
        -1 => Some(AnnotationAttachment::Record),
        0.. => Some(AnnotationAttachment::StoredMove(position as u32)),
        _ => None,
    }
}
impl Database {
    /// Read one annotation frame without opening moves, names or PGN.
    /// Validate all item framing before delivering callbacks. This does not
    /// validate attachment positions against moves or classify unsupported kinds.
    /// A missing referenced file is an error, never an empty annotation set.
    pub fn visit_annotation_facts(
        &self,
        id: u32,
        scratch: &mut Vec<u8>,
        visit: impl FnMut(AnnotationFact<'_>) -> Result<()>,
    ) -> Result<AnnotationRead> {
        let h = self.header_ref(id)?;
        self.visit_annotation_facts_for_header(&h, scratch, visit, || Ok(()))
    }

    /// Visit native annotation payloads together with resolved move identity.
    ///
    /// Unlike the logical query visitor this retains language, all three
    /// symbol slots and raw unsupported payloads. Record-level facts have
    /// no move; an unresolved stored-move attachment is explicitly None.
    /// A successful return means the complete referenced frame was read.
    /// Cancellation is checked during frame processing and selective replay.
    pub fn visit_resolved_annotation_facts(
        &self,
        id: u32,
        scratch: &mut Vec<u8>,
        visit: impl FnMut(
            AnnotationFact<'_>,
            Option<&ResolvedAnnotationMove>,
        ) -> std::result::Result<(), crate::query::NativeQueryError>,
        cancel: q::Cancellation<'_>,
    ) -> std::result::Result<AnnotationRead, crate::query::NativeQueryError> {
        cancel.check()?;
        let h = self.header_ref(id)?;
        self.visit_resolved_annotation_facts_for_header(&h, scratch, visit, cancel)
    }

    pub(crate) fn visit_resolved_annotation_facts_for_header(
        &self,
        h: &GameHeaderRef<'_>,
        scratch: &mut Vec<u8>,
        mut visit: impl FnMut(
            AnnotationFact<'_>,
            Option<&ResolvedAnnotationMove>,
        ) -> std::result::Result<(), crate::query::NativeQueryError>,
        cancel: q::Cancellation<'_>,
    ) -> std::result::Result<AnnotationRead, crate::query::NativeQueryError> {
        use crate::query::NativeQueryError as E;
        cancel.check()?;
        if h.is_deleted() {
            return Err(q::QueryError::Invalid("inactive record").into());
        }
        let read = self.visit_prepared_annotation_facts(
            h,
            scratch,
            true,
            |indices| {
                let resolved = self
                    .resolve_annotation_indices(&mut SelectedReplay::new(self), h, indices, cancel)
                    .map_err(|e| match e {
                        ResolveError::Native(e) => E::Database(e),
                        ResolveError::Contract(e) => E::Contract(e),
                    })?;
                Ok::<_, E>((indices.to_vec(), resolved))
            },
            |fact, (indices, resolved)| {
                let target = match fact.attachment {
                    AnnotationAttachment::Record => None,
                    AnnotationAttachment::StoredMove(index) => {
                        indices.binary_search(&index).ok().and_then(|i| resolved[i].as_ref())
                    }
                };
                visit(fact, target)
            },
            || Ok::<_, E>(cancel.check()?),
        )?;
        cancel.check()?;
        Ok(read)
    }

    // One validated reader for raw facts and shared logical predicates. The
    // header is already available during a scan; do not read it twice.
    pub(crate) fn visit_annotation_facts_for_header<E: From<Error>>(
        &self,
        h: &GameHeaderRef<'_>,
        scratch: &mut Vec<u8>,
        mut visit: impl FnMut(AnnotationFact<'_>) -> std::result::Result<(), E>,
        check: impl FnMut() -> std::result::Result<(), E>,
    ) -> std::result::Result<AnnotationRead, E> {
        self.visit_prepared_annotation_facts(h, scratch, false, |_| Ok(()), |f, _| visit(f), check)
    }

    // Validate one borrowed frame, gather distinct move indices if needed,
    // then deliver from the same frame (no second read/checksum/validation).
    pub(crate) fn visit_prepared_annotation_facts<E: From<Error>, T>(
        &self,
        h: &GameHeaderRef<'_>,
        scratch: &mut Vec<u8>,
        resolve: bool,
        prepare: impl FnOnce(&[u32]) -> std::result::Result<T, E>,
        mut visit: impl FnMut(AnnotationFact<'_>, &T) -> std::result::Result<(), E>,
        mut check: impl FnMut() -> std::result::Result<(), E>,
    ) -> std::result::Result<AnnotationRead, E> {
        check()?;
        let id = h.id();
        if !matches!(h.kind(), RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::corrupt(self.base(), 0, "record not eligible for annotation access").into());
        }
        let offset = self.annotation_offset(h)?;
        if offset == 0 {
            return Ok(AnnotationRead::Absent);
        }
        let invalid = || Error::corrupt(self.base(), offset, "invalid annotation attachment");
        let mut emit = |position, item_offset, annotation, prepared: &T| {
            visit(
                AnnotationFact {
                    game: id,
                    generation: self.generation(),
                    record_offset: offset,
                    item_offset,
                    attachment: attachment(position).ok_or_else(invalid)?,
                    annotation,
                },
                prepared,
            )
        };
        let mut indices = Vec::new();
        let mut collect = |position| -> std::result::Result<(), E> {
            if resolve && let Some(AnnotationAttachment::StoredMove(index)) = attachment(position) {
                if indices.len() >= 65_536 {
                    return Err(Error::corrupt(self.base(), offset, "annotation index limit").into());
                }
                indices.push(index);
            }
            Ok(())
        };
        if let Some(classic) = h.as_classic() {
            let record = self.annotations()?.of_ref(&classic, self.wide(), scratch)?;
            // Classic of_ref has already validated all item framing.
            if resolve {
                for item in record.iter() {
                    check()?;
                    collect(item?.position)?;
                }
            }
            indices.sort_unstable();
            indices.dedup();
            let prepared = prepare(&indices)?;
            for item in record.iter() {
                check()?;
                let i = item?;
                emit(i.position, i.offset, i.annotation, &prepared)?;
            }
            Ok(AnnotationRead::Present(record.count()))
        } else {
            let segment = self.annotations_segment()?.ok_or_else(|| {
                Error::corrupt(&self.members().annotations, offset, "referenced 2CBA file is missing")
            })?;
            let frame = segment.record_view_into(offset, scratch)?;
            if frame.tag() != cbvault_format::twocbh::annotations::ANNOTATION_TAG {
                return Err(Error::corrupt(self.base(), offset, "unexpected annotation frame tag").into());
            }
            let record = cbvault_format::twocbh::Annotations::from_record(frame);
            let mut count = 0u32;
            for item in record.iter_items() {
                check()?;
                let position = item?.position;
                if attachment(position).is_none() {
                    return Err(invalid().into());
                }
                collect(position)?;
                count = count.checked_add(1).ok_or_else(invalid)?;
            }
            indices.sort_unstable();
            indices.dedup();
            let prepared = prepare(&indices)?;
            for item in record.iter_items() {
                check()?;
                let i = item?;
                emit(i.position, i.offset, i.annotation, &prepared)?;
            }
            Ok(AnnotationRead::Present(count))
        }
    }

    /// Resolve one raw native attachment coordinate. Classic uses stored replay
    /// order and verifies only the traversed prefix; 2CBH uses PGN emission
    /// order and verifies the bounded complete topology.
    /// None means no such move (including trailing classic attachments).
    /// Errors are not converted to absence.
    pub fn resolve_annotation_move(&self, id: u32, stored_index: u32) -> Result<Option<ResolvedAnnotationMove>> {
        let h = self.header_ref(id)?;
        if !matches!(h.kind(), RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::corrupt(self.base(), 0, "record not eligible for attachment resolution"));
        }
        let mut found = self
            .resolve_annotation_indices(&mut SelectedReplay::new(self), &h, &[stored_index], q::Cancellation::default())
            .map_err(|e| match e {
                ResolveError::Native(e) => e,
                ResolveError::Contract(_) => Error::corrupt(self.base(), 0, "annotation attachment resource limit"),
            })?;
        Ok(found.pop().flatten())
    }

    // Resolve requested raw attachment indices. Classic retains the sparse
    // prefix replay. Modern requires emission-order topology (not SAN or PGN).
    // Unsorted and duplicate input is handled by the caller.
    pub(crate) fn resolve_annotation_indices(
        &self,
        replay: &mut SelectedReplay<'_>,
        h: &GameHeaderRef<'_>,
        indices: &[u32],
        cancel: q::Cancellation<'_>,
    ) -> std::result::Result<Vec<Option<ResolvedAnnotationMove>>, ResolveError> {
        cancel.check()?;
        if indices.is_empty() {
            return Ok(Vec::new());
        }
        if indices.len() > 65_536 || indices.windows(2).any(|w| w[0] >= w[1]) {
            return Err(q::QueryError::ResourceLimit.into());
        }
        if self.generation() == Generation::TwoCbh {
            let mut sink = ModernResolve::new(cancel);
            replay.walk(*h, &mut sink)?;
            cancel.check()?;
            return sink.resolve(indices).map_err(Into::into);
        }
        let mut sink = Resolve {
            targets: indices,
            next: 0,
            stored: 0,
            local: 0,
            path: vec![],
            pending: vec![],
            candidate: None,
            found: Vec::new(),
            invalid: false,
            cancel,
            path_bytes: 0,
        };
        replay.walk(*h, &mut sink)?;
        cancel.check()?;
        if sink.invalid {
            return Err(Error::corrupt(self.base(), 0, "annotation attachment path or resource limit").into());
        }
        sink.found.resize(indices.len(), None);
        Ok(sink.found)
    }
}

pub(crate) enum ResolveError {
    Native(Error),
    Contract(q::QueryError),
}
impl From<Error> for ResolveError {
    fn from(e: Error) -> Self {
        Self::Native(e)
    }
}
impl From<q::QueryError> for ResolveError {
    fn from(e: q::QueryError) -> Self {
        Self::Contract(e)
    }
}

struct Resolve<'a> {
    targets: &'a [u32],
    next: usize,
    stored: u32,
    local: u32,
    path: Vec<u32>,
    pending: Vec<Vec<u32>>,
    candidate: Option<ResolvedAnnotationMove>,
    found: Vec<Option<ResolvedAnnotationMove>>,
    invalid: bool,
    cancel: q::Cancellation<'a>,
    path_bytes: usize,
}
impl MoveSink for Resolve<'_> {
    fn play(&mut self, _: &Board, word: u16, _: bool) {
        if self.targets.get(self.next) == Some(&self.stored) {
            let Some(ply) = self
                .path
                .iter()
                .step_by(2)
                .try_fold(self.local, |p, &v| p.checked_add(v))
                .and_then(|p| p.checked_add(1))
            else {
                self.invalid = true;
                return;
            };
            self.path_bytes = self.path_bytes.saturating_add(self.path.len() * 4 + 64);
            if self.path_bytes > 16 * 1024 * 1024 {
                self.invalid = true;
                return;
            }
            self.candidate = Some(ResolvedAnnotationMove {
                variation: self.path.clone(),
                local_index: self.local,
                ply,
                stored_index: self.stored,
                word,
            });
        }
        match (self.stored.checked_add(1), self.local.checked_add(1)) {
            (Some(stored), Some(local)) => {
                self.stored = stored;
                self.local = local;
            }
            _ => self.invalid = true,
        }
    }
    fn played(&mut self, _: &Board) {
        if let Some(found) = self.candidate.take() {
            self.found.push(Some(found));
            self.next += 1;
        }
    }
    fn branch(&mut self) {
        let Some(anchor) = self.local.checked_sub(1) else {
            self.invalid = true;
            return;
        };
        let Some(path) = super::alternative_path(&self.path, anchor) else {
            self.invalid = true;
            return;
        };
        if self.pending.len() >= 256 {
            self.invalid = true;
            return;
        }
        self.pending.push(path);
    }
    fn resume(&mut self) {
        match self.pending.pop() {
            Some(path) => {
                self.path = path;
                self.local = 0;
            }
            None => self.invalid = true,
        }
    }
    fn stopped(&self) -> bool {
        self.invalid || self.next == self.targets.len() || self.cancel.check().is_err()
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}

// Modern native replay visits the complete main continuation before its
// deferred alternatives. 2CBA positions instead count the moves as PGN
// emission would: main move, its alternatives, then its continuation.
// Keep only topology and moves2 words; never render SAN or serialize PGN.
const MAX_MODERN_NODES: usize = 262_144;
const NONE: u32 = 0; // root is 0, real nodes are one-based

#[derive(Default)]
struct ModernNode {
    parent: u32,
    first: u32,
    last: u32,
    next: u32,
    line: u32, // first move of this alternative, or root for mainline
    local: u32,
    ply: u32,
    ordinal: u32, // zero for first child, one-based for alternatives
    word: u16,
}
struct ModernResolve<'a> {
    nodes: Vec<ModernNode>,
    current: u32,
    parent_of_last: u32,
    pending: Vec<u32>,
    limited: bool,
    cancel: q::Cancellation<'a>,
}
impl<'a> ModernResolve<'a> {
    fn new(cancel: q::Cancellation<'a>) -> Self {
        Self {
            nodes: vec![ModernNode::default()],
            current: 0,
            parent_of_last: 0,
            pending: Vec::new(),
            limited: false,
            cancel,
        }
    }

    fn resolve(self, targets: &[u32]) -> q::Result<Vec<Option<ResolvedAnnotationMove>>> {
        if self.limited {
            return Err(q::QueryError::ResourceLimit);
        }
        let mut found = Vec::with_capacity(targets.len());
        // A main step visits one main child and all its siblings before the
        // continuation. An alternative step visits its own line before the
        // next sibling. This matches pgn::emit, with no output or board work.
        let mut steps = vec![(self.nodes[0].first, false)];
        let mut emission = 0u32;
        let mut path_bytes = 0usize;
        while let Some((id, alternative)) = steps.pop() {
            self.cancel.check()?;
            if id == NONE {
                continue;
            }
            let n = &self.nodes[id as usize];
            if targets.get(found.len()) == Some(&emission) {
                let mut line = n.line;
                let mut path = Vec::new();
                while line != NONE {
                    if path.len() >= 256 {
                        return Err(q::QueryError::ResourceLimit);
                    }
                    let branch = &self.nodes[line as usize];
                    let parent = &self.nodes[branch.parent as usize];
                    let anchor = if branch.parent == NONE { 0 } else { parent.local + 1 };
                    path.extend([branch.ordinal - 1, anchor]);
                    line = parent.line;
                }
                path.reverse();
                path_bytes = path_bytes.saturating_add(path.len() * 4 + 64);
                if path_bytes > 16 * 1024 * 1024 {
                    return Err(q::QueryError::ResourceLimit);
                }
                found.push(Some(ResolvedAnnotationMove {
                    variation: path,
                    local_index: n.local,
                    ply: n.ply,
                    stored_index: id - 1,
                    word: n.word,
                }));
                if found.len() == targets.len() {
                    break;
                }
            }
            emission += 1;
            if alternative {
                // Sibling follows the complete alternative subtree.
                if n.next != NONE {
                    steps.push((n.next, true));
                }
                if n.first != NONE {
                    steps.push((n.first, false));
                }
            } else {
                // Siblings precede the main continuation.
                if n.first != NONE {
                    steps.push((n.first, false));
                }
                if n.next != NONE {
                    steps.push((n.next, true));
                }
            }
        }
        found.resize(targets.len(), None);
        Ok(found)
    }
}
impl MoveSink for ModernResolve<'_> {
    fn play(&mut self, _: &Board, word: u16, _: bool) {
        if self.nodes.len() >= MAX_MODERN_NODES {
            self.limited = true;
            return;
        }
        let id = self.nodes.len() as u32;
        let parent = &self.nodes[self.current as usize];
        let last = parent.last;
        let (line, local, ordinal) = if last == NONE {
            (parent.line, if self.current == NONE { 0 } else { parent.local + 1 }, 0)
        } else {
            (id, 0, self.nodes[last as usize].ordinal + 1)
        };
        self.nodes.push(ModernNode {
            parent: self.current,
            line,
            local,
            ordinal,
            ply: parent.ply + 1,
            word,
            ..Default::default()
        });
        if last == NONE {
            self.nodes[self.current as usize].first = id;
        } else {
            self.nodes[last as usize].next = id;
        }
        self.nodes[self.current as usize].last = id;
        self.parent_of_last = self.current;
        self.current = id;
    }
    fn played(&mut self, _: &Board) {}
    fn branch(&mut self) {
        if self.pending.len() >= 256 {
            self.limited = true;
            return;
        }
        self.pending.push(self.parent_of_last);
    }
    fn resume(&mut self) {
        match self.pending.pop() {
            Some(parent) => self.current = parent,
            None => self.limited = true,
        }
    }
    fn stopped(&self) -> bool {
        self.limited || self.cancel.check().is_err()
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
