// Copyright (c) 2026 the cbvault contributors. MIT License.

//! Training question annotations (opcode `0x09`): interactive exercises with
//! multi-language prompts, hints, candidate moves or choices, feedback, and
//! point awards.

use crate::codepage::CodePage;

/// Kind of training exercise encoded in an `0x09` annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrainingKind {
    /// Player finds one or more board moves (`1`).
    Move,
    /// Player selects from text choices (`2`).
    MultipleChoice,
    /// Any other undocumented kind number.
    Other(i32),
}

impl TrainingKind {
    #[inline]
    fn from_raw(raw: i32) -> Self {
        match raw {
            1 => Self::Move,
            2 => Self::MultipleChoice,
            other => Self::Other(other),
        }
    }
}

/// One language-tagged text entry in a training question or solution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalizedText {
    /// ChessBase language number (`0` English, `1` German, `2` French, …).
    pub language: u16,
    /// Decoded UTF-8 / Windows-1252 text (or raw decoded bytes for inline tags).
    pub text: String,
}

/// One encoded board move in a [`TrainingKind::Move`] solution (`[from, to, promo]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrainingMove {
    /// Source square index (`file * 8 + rank`, `0..=63`).
    pub from: u8,
    /// Destination square index (`file * 8 + rank`, `0..=63`).
    pub to: u8,
    /// Promotion piece code or uninitialized byte on non-promotion moves.
    pub promo: u8,
}

impl TrainingMove {
    /// Returns the ChessBase promotion character (`Q`, `N`, `B`, `R`) only when
    /// `from`/`to` form a valid pawn promotion transition and `promo` is in `2..=5`.
    /// Non-promotion training moves in real databases can carry uninitialized
    /// nonzero bytes in `promo`, so square geometry is required.
    #[inline]
    pub fn promotion_piece(self) -> Option<char> {
        if self.from >= 64 || self.to >= 64 {
            return None;
        }
        let from_file = self.from / 8;
        let from_rank = self.from % 8;
        let to_file = self.to / 8;
        let to_rank = self.to % 8;
        let pawn_promo_step =
            from_file.abs_diff(to_file) <= 1 && ((from_rank == 6 && to_rank == 7) || (from_rank == 1 && to_rank == 0));
        if !pawn_promo_step {
            return None;
        }
        Some(match self.promo {
            2 => 'Q',
            3 => 'N',
            4 => 'B',
            5 => 'R',
            _ => return None,
        })
    }

    /// Formats the coordinate move as ChessBase writes it in `[%tqu]` (e.g.
    /// `h4f3`, `f7f8Q`, `f2f1N`), appending into `out` when squares are valid.
    pub fn chessbase_uci_into(self, out: &mut String) -> bool {
        if self.from >= 64 || self.to >= 64 {
            return false;
        }
        out.push(char::from(b'a' + (self.from / 8)));
        out.push(char::from(b'1' + (self.from % 8)));
        out.push(char::from(b'a' + (self.to / 8)));
        out.push(char::from(b'1' + (self.to % 8)));
        if let Some(p) = self.promotion_piece() {
            out.push(p);
        }
        true
    }

    /// Returns the formatted coordinate move, or empty string if squares are invalid.
    pub fn chessbase_uci(self) -> String {
        let mut s = String::new();
        let _ = self.chessbase_uci_into(&mut s);
        s
    }
}

/// One candidate answer in a [`Training`] annotation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrainingSolution {
    /// Candidate move when `Training::kind` is [`TrainingKind::Move`].
    pub move_bytes: Option<TrainingMove>,
    /// Points awarded for this solution as stored (negative values stored two's complement `246..=255`).
    pub points: u8,
    /// Candidate choice texts when `Training::kind` is [`TrainingKind::MultipleChoice`].
    pub choices: Vec<LocalizedText>,
    /// Multi-language feedback texts shown after answering.
    pub feedback: Vec<LocalizedText>,
}

/// A decoded training annotation (`0x09`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Training {
    /// Question mode (board move or multiple choice).
    pub kind: TrainingKind,
    /// Time limit in seconds.
    pub time_limit: i32,
    /// Maximum question points.
    pub points: u16,
    /// Localized question prompts.
    pub questions: Vec<LocalizedText>,
    /// Additional localized texts.
    pub extras: Vec<LocalizedText>,
    /// First hint tier in each language.
    pub hints1: Vec<LocalizedText>,
    /// Second hint tier in each language.
    pub hints2: Vec<LocalizedText>,
    /// Candidate solutions / choices and their feedback.
    pub solutions: Vec<TrainingSolution>,
    /// Complete payload for lossless inspection, including unknown extensions.
    pub raw_payload: Vec<u8>,
    /// Bytes following the decoded solutions, whose semantics are not established.
    pub trailing: Vec<u8>,
    /// Classic embedded size field, retained for diagnostics.
    pub declared_size: Option<u16>,
}

struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    classic: bool,
    page: CodePage,
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.offset.checked_add(n)?;
        let slice = self.data.get(self.offset..end)?;
        self.offset = end;
        Some(slice)
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }

    fn u16_le(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_le_bytes([b[0], b[1]]))
    }

    fn i32_le(&mut self) -> Option<i32> {
        let b = self.take(4)?;
        Some(i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn text_len(&mut self) -> Option<usize> {
        if self.classic {
            Some(usize::from(self.u16_le()?))
        } else {
            let v = self.i32_le()?;
            usize::try_from(v).ok()
        }
    }

    fn text_list(&mut self) -> Option<Vec<LocalizedText>> {
        let count = usize::from(self.u16_le()?);
        let mut out = Vec::with_capacity(count.min(32));
        for _ in 0..count {
            let language = self.u16_le()?;
            let len = self.text_len()?;
            let bytes = self.take(len)?;
            out.push(LocalizedText { language, text: self.page.utf8_or(bytes) });
        }
        Some(out)
    }
}

impl Training {
    /// Parses a classic `.cba` type `0x09` payload.
    pub fn parse_classic(data: &[u8]) -> Option<Self> {
        Self::parse_inner(data, true, CodePage::WESTERN)
    }

    /// Parses a native `.2cba` type `0x09` payload.
    pub fn parse_v2(data: &[u8]) -> Option<Self> {
        Self::parse_inner(data, false, CodePage::WESTERN)
    }

    /// Parses either a classic or 2CBH training annotation payload.
    pub fn parse(data: &[u8], classic: bool) -> Option<Self> {
        Self::parse_inner(data, classic, CodePage::WESTERN)
    }

    /// Parse either format using the selected legacy text fallback.
    pub fn parse_with_codepage(data: &[u8], classic: bool, page: CodePage) -> Option<Self> {
        Self::parse_inner(data, classic, page)
    }

    fn parse_inner(data: &[u8], classic: bool, page: CodePage) -> Option<Self> {
        let mut r = Reader { data, offset: 0, classic, page };
        let (kind_raw, declared_size) = if classic {
            let ver = r.take(2)?;
            if ver != [1, 0] {
                return None;
            }
            let k = i32::from(r.u8()?);
            let sublen = r.u16_le()?;
            (k, Some(sublen))
        } else {
            let marker = r.take(2)?;
            if marker != [1, 1] {
                return None;
            }
            (r.i32_le()?, None)
        };
        let kind = TrainingKind::from_raw(kind_raw);
        let time_limit = r.i32_le()?;
        let points = r.u16_le()?;
        let questions = r.text_list()?;
        let extras = r.text_list()?;
        let hints1 = r.text_list()?;
        let hints2 = r.text_list()?;
        let sol_count = usize::from(r.u8()?);
        let mut solutions = Vec::with_capacity(sol_count.min(32));
        for _ in 0..sol_count {
            match kind {
                TrainingKind::Move => {
                    let mv = r.take(3)?;
                    let sol_points = r.u8()?;
                    let feedback = r.text_list()?;
                    solutions.push(TrainingSolution {
                        move_bytes: Some(TrainingMove { from: mv[0], to: mv[1], promo: mv[2] }),
                        points: sol_points,
                        choices: Vec::new(),
                        feedback,
                    });
                }
                TrainingKind::MultipleChoice => {
                    let sol_points = r.u8()?;
                    let choices = r.text_list()?;
                    let feedback = r.text_list()?;
                    solutions.push(TrainingSolution { move_bytes: None, points: sol_points, choices, feedback });
                }
                TrainingKind::Other(_) => return None,
            }
        }
        Some(Self {
            kind,
            time_limit,
            points,
            questions,
            extras,
            hints1,
            hints2,
            solutions,
            raw_payload: data.to_vec(),
            trailing: data[r.offset..].to_vec(),
            declared_size,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_text(out: &mut Vec<u8>, lang: u16, s: &str, classic: bool) {
        out.extend_from_slice(&lang.to_le_bytes());
        if classic {
            out.extend_from_slice(&(s.len() as u16).to_le_bytes());
        } else {
            out.extend_from_slice(&(s.len() as i32).to_le_bytes());
        }
        out.extend_from_slice(s.as_bytes());
    }

    #[test]
    fn move_training_parses_classic_and_v2_including_promotions() {
        let mut classic = vec![1, 0, 1, 0, 0];
        classic.extend_from_slice(&300i32.to_le_bytes());
        classic.extend_from_slice(&10u16.to_le_bytes());
        classic.extend_from_slice(&1u16.to_le_bytes());
        push_text(&mut classic, 0, "Mate in 2?", true);
        classic.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // extras, hints1, hints2
        classic.push(2); // 2 solutions
        classic.extend_from_slice(&[0x2e, 0x2f, 0x03, 10]); // f7->f8=N (0x2e=f7, 0x2f=f8, promo=3=N)
        classic.extend_from_slice(&1u16.to_le_bytes());
        push_text(&mut classic, 0, "Nice underpromotion", true);
        classic.extend_from_slice(&[0x23, 0x2d, 0x19, 254]); // e4->f6 with uninit promo byte 0x19, -2 pts (254)
        classic.extend_from_slice(&0u16.to_le_bytes());
        let len = (classic.len() - 3) as u16;
        classic[3..5].copy_from_slice(&len.to_le_bytes());

        let parsed = Training::parse_classic(&classic).expect("classic move training");
        assert_eq!(parsed.kind, TrainingKind::Move);
        assert_eq!(parsed.time_limit, 300);
        assert_eq!(parsed.points, 10);
        assert_eq!(parsed.solutions.len(), 2);
        assert_eq!(parsed.solutions[0].move_bytes.unwrap().chessbase_uci(), "f7f8N");
        assert_eq!(parsed.solutions[1].move_bytes.unwrap().chessbase_uci(), "e4f6");
        assert_eq!(parsed.solutions[1].points, 254);
        assert_eq!(parsed.raw_payload, classic);
        assert_eq!(parsed.declared_size, Some(len));
        assert!(parsed.trailing.is_empty());
        classic.extend([0x12, 0x34]);
        assert_eq!(Training::parse_classic(&classic).unwrap().trailing, [0x12, 0x34]);

        assert_eq!((TrainingMove { from: 0x29, to: 0x28, promo: 2 }).chessbase_uci(), "f2f1Q");
        assert_eq!((TrainingMove { from: 0x29, to: 0x28, promo: 4 }).chessbase_uci(), "f2f1B");
        assert_eq!((TrainingMove { from: 0x29, to: 0x28, promo: 5 }).chessbase_uci(), "f2f1R");
        // Non-pawn rank transition ignores promo nibble noise
        assert_eq!((TrainingMove { from: 0x2d, to: 0x2f, promo: 2 }).chessbase_uci(), "f6f8");
    }

    #[test]
    fn multiple_choice_training_parses_v2_and_classic() {
        let mut v2 = vec![1, 1];
        v2.extend_from_slice(&2i32.to_le_bytes());
        v2.extend_from_slice(&600i32.to_le_bytes());
        v2.extend_from_slice(&30u16.to_le_bytes());
        v2.extend_from_slice(&1u16.to_le_bytes());
        push_text(&mut v2, 0, "Evaluate:", false);
        v2.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        v2.push(1);
        v2.push(30);
        v2.extend_from_slice(&1u16.to_le_bytes());
        push_text(&mut v2, 0, "Roughly balanced", false);
        v2.extend_from_slice(&1u16.to_le_bytes());
        push_text(&mut v2, 0, "Correct", false);

        let parsed = Training::parse_v2(&v2).expect("v2 multiple choice");
        assert_eq!(parsed.kind, TrainingKind::MultipleChoice);
        assert_eq!(parsed.solutions[0].choices[0].text, "Roughly balanced");
        assert_eq!(parsed.solutions[0].feedback[0].text, "Correct");
        assert_eq!(parsed.raw_payload, v2);
        for n in 0..v2.len() {
            assert!(Training::parse_v2(&v2[..n]).is_none(), "truncation {n}");
        }
    }
}
