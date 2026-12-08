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
    /// Zero-based move index in native stored order, not a mainline ply.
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

    /// Resolve one stored move index without constructing a move tree.
    /// None means no such move (including trailing classic attachments).
    /// Errors are not converted to absence. Only the traversed prefix is verified.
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

    // Resolve only requested stored indices, in one selected replay. Unsorted
    // and duplicate input is handled by the caller; no move tree is allocated.
    pub(crate) fn resolve_annotation_indices(
        &self,
        replay: &mut SelectedReplay<'_>,
        h: &GameHeaderRef<'_>,
        indices: &[u32],
        cancel: q::Cancellation<'_>,
    ) -> std::result::Result<Vec<Option<ResolvedAnnotationMove>>, ResolveError> {
        self.resolve_annotation_indices_with(replay, h, indices, cancel, |path, local, ply, stored, word| {
            ResolvedAnnotationMove { variation: path.to_vec(), local_index: local, ply, stored_index: stored, word }
        })
    }

    // The same validated traversal projects either real witness coordinates
    // or a compact membership observation. Keep all path/resource checks.
    pub(crate) fn resolve_annotation_indices_with<T>(
        &self,
        replay: &mut SelectedReplay<'_>,
        h: &GameHeaderRef<'_>,
        indices: &[u32],
        cancel: q::Cancellation<'_>,
        project: impl FnMut(&[u32], u32, u32, u32, u16) -> T,
    ) -> std::result::Result<Vec<Option<T>>, ResolveError> {
        cancel.check()?;
        if indices.is_empty() {
            return Ok(Vec::new());
        }
        if indices.len() > 65_536 || indices.windows(2).any(|w| w[0] >= w[1]) {
            return Err(q::QueryError::ResourceLimit.into());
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
            project,
        };
        replay.walk(*h, &mut sink)?;
        cancel.check()?;
        if sink.invalid {
            return Err(Error::corrupt(self.base(), 0, "annotation attachment path or resource limit").into());
        }
        sink.found.resize_with(indices.len(), || None);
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

struct Resolve<'a, T, F> {
    targets: &'a [u32],
    next: usize,
    stored: u32,
    local: u32,
    path: Vec<u32>,
    pending: Vec<Vec<u32>>,
    candidate: Option<T>,
    found: Vec<Option<T>>,
    invalid: bool,
    cancel: q::Cancellation<'a>,
    path_bytes: usize,
    project: F,
}
impl<T, F: FnMut(&[u32], u32, u32, u32, u16) -> T> MoveSink for Resolve<'_, T, F> {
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
            self.candidate = Some((self.project)(&self.path, self.local, ply, self.stored, word));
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
