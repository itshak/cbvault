//! Borrowed native annotation facts, independent of moves and PGN decoding.
use super::{Database, Error, Generation, Result, search::SelectedReplay};
use cbvault_chess::decode::MoveSink;
use cbvault_format::game::{
    RecordKind,
    annotations::{Annotation, Kind},
};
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
        mut visit: impl FnMut(AnnotationFact<'_>) -> Result<()>,
    ) -> Result<AnnotationRead> {
        let h = self.header_ref(id)?;
        if !matches!(h.kind(), RecordKind::Game | RecordKind::Analysis) {
            return Err(Error::corrupt(self.base(), 0, "record not eligible for annotation access"));
        }
        let offset = self.annotation_offset(&h)?;
        if offset == 0 {
            return Ok(AnnotationRead::Absent);
        }
        let invalid = || Error::corrupt(self.base(), offset, "invalid annotation attachment");
        let mut emit = |position, item_offset, annotation| {
            visit(AnnotationFact {
                game: id,
                generation: self.generation(),
                record_offset: offset,
                item_offset,
                attachment: attachment(position).ok_or_else(invalid)?,
                annotation,
            })
        };
        if let Some(classic) = h.as_classic() {
            let record = self.annotations()?.of_ref(&classic, self.wide(), scratch)?;
            for item in record.iter() {
                if attachment(item?.position).is_none() {
                    return Err(invalid());
                }
            }
            for item in record.iter() {
                let i = item?;
                emit(i.position, i.offset, i.annotation)?;
            }
            Ok(AnnotationRead::Present(record.count()))
        } else {
            let segment = self.annotations_segment()?.ok_or_else(|| {
                Error::corrupt(&self.members().annotations, offset, "referenced 2CBA file is missing")
            })?;
            let frame = segment.record_view_into(offset, scratch)?;
            if frame.tag() != cbvault_format::twocbh::annotations::ANNOTATION_TAG {
                return Err(Error::corrupt(self.base(), offset, "unexpected annotation frame tag"));
            }
            let record = cbvault_format::twocbh::Annotations::from_record(frame);
            let mut count = 0u32;
            for item in record.iter_items() {
                if attachment(item?.position).is_none() {
                    return Err(invalid());
                }
                count = count.checked_add(1).ok_or_else(invalid)?;
            }
            for item in record.iter_items() {
                let i = item?;
                emit(i.position, i.offset, i.annotation)?;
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
        let mut sink = Resolve {
            target: stored_index,
            stored: 0,
            local: 0,
            path: vec![],
            pending: vec![],
            candidate: None,
            found: None,
            invalid: false,
        };
        SelectedReplay::new(self).walk(h, &mut sink)?;
        if sink.invalid {
            return Err(Error::corrupt(self.base(), 0, "annotation attachment path overflow"));
        }
        Ok(sink.found)
    }
}
struct Resolve {
    target: u32,
    stored: u32,
    local: u32,
    path: Vec<u32>,
    pending: Vec<Vec<u32>>,
    candidate: Option<ResolvedAnnotationMove>,
    found: Option<ResolvedAnnotationMove>,
    invalid: bool,
}
impl MoveSink for Resolve {
    fn play(&mut self, _: &Board, word: u16, _: bool) {
        if self.stored == self.target {
            self.candidate = Some(ResolvedAnnotationMove {
                variation: self.path.clone(),
                local_index: self.local,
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
        self.found = self.candidate.take();
    }
    fn branch(&mut self) {
        let Some(anchor) = self.local.checked_sub(1) else {
            self.invalid = true;
            return;
        };
        let mut path = self.path.clone();
        if anchor == 0 && !path.is_empty() {
            let last = path.last_mut().expect("nonempty");
            let Some(n) = last.checked_add(1) else {
                self.invalid = true;
                return;
            };
            *last = n;
        } else {
            if path.len() >= 256 {
                self.invalid = true;
                return;
            }
            path.extend([anchor, 0]);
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
        self.invalid || self.found.is_some()
    }
    fn wants_variation_caches(&self) -> bool {
        false
    }
}
