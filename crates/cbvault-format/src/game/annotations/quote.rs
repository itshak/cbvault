// Copyright (c) 2026 the oschess-cb-bridge contributors
// Modified for cbvault (MIT License). See docs/provenance.md.

//! Game quotations (type `13`): a game quoted in a comment, with a header of
//! its own. The layout is in `docs/format-notes.md`; what is not understood
//! is kept in the annotation's data. [`Quotation::chessbase_text`] is the
//! reading form's text, as ChessBase's own PGN writes it — its evidence is
//! ChessBase's own export, which this reproduces field for field.
//!
//! Ported from `cbformat`'s `game/annotations/quote.rs` (MIT,
//! `oschess-cb-bridge` @ `ca9e8f8e`), the classic parser only: the 2CBH
//! quotation's moves and set-up come with 2CBH reading. See
//! `docs/provenance.md`.

use crate::codepage::CodePage;
use crate::game::{Date, Eco};

/// A player of a quoted game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotedPlayer {
    /// The last name.
    pub last: String,
    /// The first name.
    pub first: String,
    /// The rating, 0 when unknown.
    pub elo: u16,
}

/// A decoded game quotation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quotation {
    /// The quoted game's white player.
    pub white: QuotedPlayer,
    /// The quoted game's black player.
    pub black: QuotedPlayer,
    /// The quoted game's event.
    pub event: String,
    /// The quoted game's site.
    pub site: String,
    /// The quoted game's date.
    pub date: Date,
    /// The event's type byte: bit `0x20` blitz, `0x40` rapid, `0x80`
    /// correspondence; the low bits the kind of event.
    pub kind: u8,
    /// The number of rounds.
    pub round: u8,
    /// Stored as a signed byte; ChessBase shows a negative one as its 16-bit
    /// two's complement.
    pub subround: i8,
    /// 0 black won, 1 draw, 2 white won.
    pub result: u8,
    /// The quoted game's ECO.
    pub eco: Eco,
}

/// Reads bytes in order, `None` past the end.
struct Cursor<'a> {
    page: CodePage,
    b: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let s = self.b.get(self.i..self.i.checked_add(n)?)?;
        self.i += n;
        Some(s)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn be16(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }
    fn be32(&mut self) -> Option<i32> {
        Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
    /// A classic string: a length byte, the text and a zero.
    fn classic(&mut self) -> Option<String> {
        let n = self.u8()? as usize;
        let s = self.take(n)?;
        self.take(1)?;
        Some(self.page.utf8_or(s))
    }
}

impl Quotation {
    /// A classic quotation's data, the bytes after the type. Its header is
    /// read; the moves of a classic quotation are not understood and stay in
    /// the data. `None` when it does not have the known layout.
    pub fn parse_classic(data: &[u8]) -> Option<Quotation> {
        Self::parse_classic_with_codepage(data, CodePage::WESTERN)
    }

    /// Parse classic quotation strings with an explicit legacy fallback.
    pub fn parse_classic_with_codepage(data: &[u8], page: CodePage) -> Option<Quotation> {
        let mut c = Cursor { b: data, i: 0, page };
        c.take(6)?; // size, mode, unknown
        let (white, black) = (c.classic()?, c.classic()?);
        let (white_elo, black_elo, eco) = (c.be16()?, c.be16()?, c.be16()?);
        let (event, site) = (c.classic()?, c.classic()?);
        let date = c.be32()?;
        let kind = c.be16()?.to_le_bytes()[0];
        c.take(2 + 4)?; // nation, unknown and rounds
        let subround = c.u8()? as i8;
        let round = c.u8()?;
        let result = c.u8()?;
        let split = |s: &str| match s.split_once(',') {
            Some((last, first)) => (last.to_string(), first.to_string()),
            None => (s.to_string(), String::new()),
        };
        let ((wl, wf), (bl, bf)) = (split(&white), split(&black));
        Some(Quotation {
            white: QuotedPlayer { last: wl, first: wf, elo: white_elo },
            black: QuotedPlayer { last: bl, first: bf, elo: black_elo },
            event,
            site,
            date: Date(date),
            kind,
            round,
            subround,
            result,
            eco: Eco::from_field(eco),
        })
    }
}

/// A decoded game quotation with optional embedded setup position and quoted moves (`0x13`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QuotedGame {
    /// Decoded header metadata of the quoted game.
    pub header: Quotation,
    /// Optional 64-byte column-major ChessBase setup board (`flag == 0x00`).
    pub setup_board: Option<[u8; 64]>,
    /// Optional 13-byte trailing position state accompanying `setup_board`.
    pub setup_state: Option<[u8; 13]>,
    /// Embedded 5-byte quoted move records (native `.2cba` layout).
    pub moves: Vec<[u8; 5]>,
}

/// Bytes from the end of the event to the quoted game's source title. The
/// date (4 bytes) and the event's type byte are the first of them.
const V2_BEFORE_SOURCE: usize = 12;
/// Bytes between the publisher and the annotator.
const V2_BEFORE_ANNOTATOR: usize = 10;
/// Fixed bytes after the annotator, before the self-sized block: the ratings
/// at 0 and 2, the result at 6, the round at 15 and the subround at 16.
const V2_AFTER_ANNOTATOR: usize = 25;

/// One of a 2CBH quotation's strings at `*i`: a length byte, then that many
/// bytes, the last usually a NUL, which is dropped.
fn v2_string<'a>(data: &'a [u8], i: &mut usize) -> Option<&'a [u8]> {
    let len = usize::from(*data.get(*i)?);
    let s = data.get(*i + 1..(*i + 1).checked_add(len)?)?;
    *i += 1 + len;
    Some(s.strip_suffix(b"\0").unwrap_or(s))
}

/// Parsed 2CBH quotation header plus its trailing source title, annotator,
/// and the offset of its self-sized block.
struct ParsedV2Header {
    quotation: Quotation,
    source: String,
    annotator: String,
    block_offset: Option<usize>,
}

/// Outcome of parsing a 2CBH `0x13` payload's header.
#[allow(clippy::large_enum_variant)]
enum V2HeaderOutcome {
    /// A recognized quotation with at least one player surname.
    Quotation(ParsedV2Header),
    /// A structurally valid `[1, 1]` or `[1, 2]` payload with both player
    /// surnames empty (ordinary metadata / unnamed record omitted in PGN).
    Unnamed,
    /// Malformed, truncated, or unrecognized prefix.
    Invalid,
}

/// Validates the complete trailing structure of an unnamed 2CBH `0x13` payload
/// starting immediately after its six header strings: date/fixed bytes, source,
/// publisher, annotator, fixed fields, self-sized block, setup position flag,
/// 5-byte moves, and optional 4-byte zero terminator.
fn validate_v2_unnamed_tail(data: &[u8], i: usize) -> Option<()> {
    let len_i32 = |pos: usize| -> Option<usize> {
        let b: [u8; 4] = data.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
        usize::try_from(i32::from_le_bytes(b)).ok()
    };
    let mut j = i.checked_add(V2_BEFORE_SOURCE)?;
    v2_string(data, &mut j)?;
    v2_string(data, &mut j)?;
    j = j.checked_add(V2_BEFORE_ANNOTATOR)?;
    v2_string(data, &mut j)?;
    j = j.checked_add(V2_AFTER_ANNOTATOR)?;
    let block_len = len_i32(j)?;
    j = j.checked_add(4)?.checked_add(block_len)?;
    let flag = *data.get(j)?;
    j += 1;
    match flag {
        0x01 => {
            j = j.checked_add(2)?;
            data.get(..j)?;
        }
        0x00 => {
            j = j.checked_add(77)?;
            data.get(..j)?;
        }
        _ => return None,
    }
    let move_count = len_i32(j)?;
    j = j.checked_add(4)?.checked_add(move_count.checked_mul(5)?)?;
    data.get(..j)?;
    if j.checked_add(4) == Some(data.len()) && data[j..j + 4] == [0, 0, 0, 0] {
        j += 4;
    }
    (j == data.len()).then_some(())
}

/// A 2CBH quotation's header, source/annotator strings, and the offset of its
/// self-sized block (`None` when the quotation ends before its annotator).
///
/// After the event come the date, the event type and further fixed bytes, then
/// the quoted game's source title and publisher, ten bytes, and its annotator:
/// three strings with a one-byte length that counts the NUL. Mega Database
/// 2026 leaves all three empty (`01 00`), so its ratings, result and rounds sit
/// at a fixed distance from the event; Mega Database 2027 fills them
/// (`CBM 059`, `ChessBase`, `Kasparov,Garry`), and those fields follow the
/// annotator instead. ChessBase emits the source title and `[annotator]` in PGN
/// when non-empty, and omits the publisher.
fn parse_v2_header_outcome(data: &[u8], page: CodePage) -> V2HeaderOutcome {
    // Real 2CBH quotations start `[1, 1]` or `[1, 2]`; ordinary metadata or
    // unnamed entries share the prefix but carry no player names, so the names
    // decide whether a quotation label is emitted. Unnamed payloads are only
    // accepted when their full binary structure is intact.
    if data.len() < 16 || !(data.starts_with(&[1, 1]) || data.starts_with(&[1, 2])) {
        return V2HeaderOutcome::Invalid;
    }
    let mut i = 10; // skip 10-byte prefix
    let mut get_str = || v2_string(data, &mut i).map(|text| page.utf8_or(text));
    let Some(white_last) = get_str() else { return V2HeaderOutcome::Invalid };
    let Some(white_first) = get_str() else { return V2HeaderOutcome::Invalid };
    let Some(black_last) = get_str() else { return V2HeaderOutcome::Invalid };
    let Some(black_first) = get_str() else { return V2HeaderOutcome::Invalid };
    let Some(site) = get_str() else { return V2HeaderOutcome::Invalid };
    let Some(event) = get_str() else { return V2HeaderOutcome::Invalid };
    if white_last.is_empty() && black_last.is_empty() {
        return if validate_v2_unnamed_tail(data, i).is_some() {
            V2HeaderOutcome::Unnamed
        } else {
            V2HeaderOutcome::Invalid
        };
    }
    let Some(date_slice) = data.get(i..i + 4) else { return V2HeaderOutcome::Invalid };
    let Ok(date_bytes): std::result::Result<[u8; 4], _> = date_slice.try_into() else {
        return V2HeaderOutcome::Invalid;
    };
    let date = i32::from_le_bytes(date_bytes);
    let kind = *data.get(i + 4).unwrap_or(&0);
    // A quotation cut short before its annotator keeps the fields it has
    // (names, event, date) and reports the rest as unknown, as before.
    let mut source = String::new();
    let mut annotator = String::new();
    let after_annotator = (|| {
        let mut j = i.checked_add(V2_BEFORE_SOURCE)?;
        source = page.utf8_or(v2_string(data, &mut j)?);
        let _publisher = v2_string(data, &mut j)?;
        j = j.checked_add(V2_BEFORE_ANNOTATOR)?;
        annotator = page.utf8_or(v2_string(data, &mut j)?);
        Some(j)
    })();
    let at = |offset: usize| after_annotator?.checked_add(offset);
    let u16_at =
        |offset| at(offset).and_then(|o| data.get(o..o.checked_add(2)?)).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let u8_at = |offset| at(offset).and_then(|o| data.get(o).copied());
    let white_elo = u16_at(0).unwrap_or(0);
    let black_elo = u16_at(2).unwrap_or(0);
    let result_byte = u8_at(6).unwrap_or(3);
    let round = u8_at(15).unwrap_or(0);
    let subround = u8_at(16).unwrap_or(0) as i8;
    let result = match result_byte {
        0 => 0, // 0-1
        1 => 1, // draw (1/2-1/2)
        2 => 2, // 1-0
        _ => 3, // unknown / line
    };
    V2HeaderOutcome::Quotation(ParsedV2Header {
        quotation: Quotation {
            white: QuotedPlayer { last: white_last, first: white_first, elo: white_elo },
            black: QuotedPlayer { last: black_last, first: black_first, elo: black_elo },
            event,
            site,
            date: Date(date),
            kind,
            round,
            subround,
            result,
            eco: Eco::None,
        },
        source,
        annotator,
        block_offset: at(V2_AFTER_ANNOTATOR),
    })
}

fn parse_v2_header_and_cursor(data: &[u8], page: CodePage) -> Option<(Quotation, Option<usize>)> {
    match parse_v2_header_outcome(data, page) {
        V2HeaderOutcome::Quotation(parsed) => Some((parsed.quotation, parsed.block_offset)),
        V2HeaderOutcome::Unnamed | V2HeaderOutcome::Invalid => None,
    }
}

impl Quotation {
    /// A 2CBH quotation's data, the bytes after the type code.
    pub fn parse_v2(data: &[u8]) -> Option<Quotation> {
        Self::parse_v2_with_codepage(data, CodePage::WESTERN)
    }

    /// Parse native quotation strings with an explicit legacy fallback.
    pub fn parse_v2_with_codepage(data: &[u8], page: CodePage) -> Option<Quotation> {
        parse_v2_header_and_cursor(data, page).map(|(q, _)| q)
    }

    /// Parses a 2CBH `0x13` payload and formats its ChessBase PGN label into
    /// `out`, including the source title and `[annotator]` when present.
    ///
    /// Returns:
    /// - `Some(true)` when a quotation label was written into `out`.
    /// - `Some(false)` when the payload is a structurally valid `[1, 1]` or
    ///   `[1, 2]` entry with no player names (omitted by ChessBase in PGN).
    /// - `None` when the payload is malformed or has an unrecognized prefix.
    pub fn parse_v2_chessbase_text_into(data: &[u8], out: &mut String) -> Option<bool> {
        Self::parse_v2_chessbase_text_with_codepage(data, out, CodePage::WESTERN)
    }

    /// Render native quotation using the selected legacy fallback.
    pub fn parse_v2_chessbase_text_with_codepage(data: &[u8], out: &mut String, page: CodePage) -> Option<bool> {
        match parse_v2_header_outcome(data, page) {
            V2HeaderOutcome::Quotation(parsed) => {
                parsed.quotation.chessbase_text_with_source_into(&parsed.source, &parsed.annotator, out);
                Some(true)
            }
            V2HeaderOutcome::Unnamed => {
                out.clear();
                Some(false)
            }
            V2HeaderOutcome::Invalid => None,
        }
    }

    /// Parses a native 2CBH `0x13` quotation together with its optional 64-byte
    /// setup board and 5-byte quoted move records.
    pub fn parse_v2_with_moves(data: &[u8]) -> Option<QuotedGame> {
        Self::parse_v2_with_moves_and_codepage(data, CodePage::WESTERN)
    }

    /// Parse native quotation and optional moves with explicit text fallback.
    pub fn parse_v2_with_moves_and_codepage(data: &[u8], page: CodePage) -> Option<QuotedGame> {
        let (header, block) = parse_v2_header_and_cursor(data, page)?;
        let len_i32 = |pos: usize| -> Option<usize> {
            let b: [u8; 4] = data.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
            usize::try_from(i32::from_le_bytes(b)).ok()
        };
        // A block that states its own length (teams, ratings and more; its
        // inner layout differs between Mega Database 2026 and 2027).
        let block = block?;
        let mut p = block.checked_add(4)?.checked_add(len_i32(block)?)?;
        let flag = *data.get(p)?;
        p += 1;
        let (setup_board, setup_state) = match flag {
            0x01 => {
                p = p.checked_add(2)?;
                (None, None)
            }
            0x00 => {
                let board: [u8; 64] = data.get(p..p + 64)?.try_into().ok()?;
                let state: [u8; 13] = data.get(p + 64..p + 77)?.try_into().ok()?;
                p += 77;
                (Some(board), Some(state))
            }
            _ => return None,
        };
        let move_count = len_i32(p)?;
        p += 4;
        let mv_bytes = move_count.checked_mul(5)?;
        let mv_slice = data.get(p..p.checked_add(mv_bytes)?)?;
        let moves = mv_slice.as_chunks::<5>().0.to_vec();
        Some(QuotedGame { header, setup_board, setup_state, moves })
    }

    /// Parses either a classic or 2CBH quotation.
    pub fn parse(data: &[u8]) -> Option<Quotation> {
        Self::parse_with_codepage(data, CodePage::WESTERN)
    }

    /// Parse either quotation generation with explicit legacy fallback.
    pub fn parse_with_codepage(data: &[u8], page: CodePage) -> Option<Quotation> {
        if data.starts_with(&[1, 2]) {
            Self::parse_v2_with_codepage(data, page).or_else(|| Self::parse_classic_with_codepage(data, page))
        } else {
            Self::parse_classic_with_codepage(data, page).or_else(|| Self::parse_v2_with_codepage(data, page))
        }
    }

    /// The quotation as ChessBase writes it in its own PGN export: the result,
    /// both players as `Last,F (Elo)`, the event with its site and its speed
    /// unless the title holds them, the year unless the title holds it, and
    /// the round. A draw is `½-½`, as Mega Database 2025's own export writes
    /// it (2,451 of them; the ancestor's notes saw `1/2` in Update41).
    ///
    /// Writes into the caller's buffer — the export path reuses one — with no
    /// allocation; [`Quotation::chessbase_text`] returns the same text owned.
    pub fn chessbase_text_into(&self, out: &mut String) {
        out.clear();
        // A result ChessBase does not know is written as nothing at all: the
        // Mega's `Kan,I-Botvinnik,M Moscow training m2 1953` quote of game
        // 134450, `Lasker,E-Parnall,G GBR tour sim Great Britain 1898` of
        // 139965 — a `*` would be ours alone.
        match self.result {
            0 => out.push_str("0-1 "),
            1 => out.push_str("\u{bd}-\u{bd} "),
            2 => out.push_str("1-0 "),
            _ => {}
        }
        out.push_str(self.white.last.trim());
        if !self.white.first.trim().is_empty() {
            let initial = self.white.first.trim().chars().next().expect("a first name");
            out.push(',');
            out.push(initial);
        }
        if self.white.elo > 0 {
            out.push_str(" (");
            push_number(out, u64::from(self.white.elo));
            out.push(')');
        }
        out.push('-');
        out.push_str(self.black.last.trim());
        if !self.black.first.trim().is_empty() {
            let initial = self.black.first.trim().chars().next().expect("a first name");
            out.push(',');
            out.push(initial);
        }
        if self.black.elo > 0 {
            out.push_str(" (");
            push_number(out, u64::from(self.black.elo));
            out.push(')');
        }
        // The event is written as stored, its trailing space and all: that
        // space is what the export shows before the year (`Leningrad masters
        //  1933`, `Paris  1934`). The site is written as stored too, but it is
        // left out where the event already holds it (game 327778: the event
        // `17th Championship of Moscow ` and the site `Moscow ` ship once).
        let event = self.event.as_str();
        let has_event = !event.is_empty();
        let title_start = out.len();
        if has_event {
            out.push(' ');
            out.push_str(event);
        }
        let site = self.site.as_str();
        if !site.trim().is_empty() && !event.contains(site) {
            if has_event || !out.ends_with(' ') {
                out.push(' ');
            }
            out.push_str(site);
        }
        for (bit, label) in [(0x20, "blitz"), (0x40, "rapid")] {
            if self.kind & bit != 0 && !contains_ignore_case(event, label) {
                out.push(' ');
                out.push_str(label);
            }
        }
        // The year is left out where the title already holds it — the event,
        // the site and the speed labels, as the accumulated title does.
        let year = self.date.year();
        if year > 0 && !contains_number(&out[title_start..], year) {
            // An empty event and site leave their separator behind, as the
            // export writes `Spielmann,A-NN  1922` (game 63811); when the
            // title holds a site the empty event writes nothing extra.
            if !has_event && out.len() == title_start {
                out.push(' ');
            }
            out.push(' ');
            push_number(out, u64::from(year));
        }
        let sub = i16::from(self.subround) as u16;
        match (self.round, sub) {
            (0, 0) => {}
            (0, s) => {
                out.push_str(" [");
                push_number(out, u64::from(s));
                out.push(']');
            }
            (r, 0) => {
                out.push_str(" (");
                push_number(out, u64::from(r));
                out.push(')');
            }
            (r, s) => {
                out.push_str(" (");
                push_number(out, u64::from(r));
                out.push('.');
                push_number(out, u64::from(s));
                out.push(')');
            }
        }
    }

    /// [`Quotation::chessbase_text_into`], followed by the optional source
    /// title and `[annotator]` as ChessBase writes them for 2CBH quotations
    /// carrying those fields (e.g. `... (3.1) CBM 059 [Kasparov,G]`).
    pub fn chessbase_text_with_source_into(&self, source: &str, annotator: &str, out: &mut String) {
        self.chessbase_text_into(out);
        let source = source.trim();
        if !source.is_empty() {
            out.push(' ');
            out.push_str(source);
        }
        let annotator = annotator.trim();
        if !annotator.is_empty() {
            out.push_str(" [");
            if let Some((last, first)) = annotator.split_once(',') {
                out.push_str(last.trim());
                if let Some(initial) = first.trim().chars().next() {
                    out.push(',');
                    out.push(initial);
                }
            } else {
                out.push_str(annotator);
            }
            out.push(']');
        }
    }

    /// [`Quotation::chessbase_text_into`], returning the text owned.
    pub fn chessbase_text(&self) -> String {
        let mut out = String::new();
        self.chessbase_text_into(&mut out);
        out
    }
}

/// A number in decimal, without the formatting machinery.
#[inline]
fn push_number(out: &mut String, n: u64) {
    let mut digits = [0u8; 20];
    let mut i = digits.len();
    let mut n = n;
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for &b in &digits[i..] {
        out.push(char::from(b));
    }
}

/// Whether `haystack` holds `needle`, ignoring ASCII case. A case-insensitive
/// search over the event, without the `to_lowercase()` allocation the older
/// writer made per quotation.
#[inline]
fn contains_ignore_case(haystack: &str, needle: &str) -> bool {
    let haystack = haystack.as_bytes();
    let needle = needle.as_bytes();
    if needle.is_empty() || needle.len() > haystack.len() {
        return needle.is_empty();
    }
    haystack.windows(needle.len()).any(|window| window.eq_ignore_ascii_case(needle))
}

/// Whether `text` holds the number `n` in decimal, the test the year needs.
#[inline]
fn contains_number(text: &str, n: u16) -> bool {
    let mut digits = [0u8; 5];
    let mut i = digits.len();
    let mut n = u32::from(n);
    loop {
        i -= 1;
        digits[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    text.as_bytes().windows(digits.len() - i).any(|w| w == &digits[i..])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A classic quotation record: a six-byte header, then each field of the
    /// layout `docs/format-notes.md` gives, every string a length byte, the
    /// text and a zero, every integer big-endian.
    fn classic(white: &str, black: &str, event: &str) -> Vec<u8> {
        let mut d = vec![0x60, 0, 0, 0, 0, 0];
        for s in [white, black] {
            d.push(s.len() as u8);
            d.extend_from_slice(s.as_bytes());
            d.push(0);
        }
        d.extend_from_slice(&2450u16.to_be_bytes()); // white's rating
        d.extend_from_slice(&2500u16.to_be_bytes()); // black's rating
        d.extend_from_slice(&43264u16.to_be_bytes()); // ECO D37: (337 + 1) * 128
        for s in [event, "Wijk aan Zee"] {
            d.push(s.len() as u8);
            d.extend_from_slice(s.as_bytes());
            d.push(0);
        }
        d.extend_from_slice(&(1999i32 << 9 | 1 << 5 | 1).to_be_bytes()); // packed date 1999.01.01
        d.extend_from_slice(&0u16.to_be_bytes()); // kind
        d.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // nation, unknown, rounds
        d.extend_from_slice(&[0, 1, 2]); // subround, round, result
        d
    }

    #[test]
    fn a_classical_quotation_reads_its_header() {
        let q =
            Quotation::parse_classic(&classic("Kasparov, Garry", "Karpov, Anatoly", "Linares")).expect("the layout");
        assert_eq!(q.white.last, "Kasparov");
        assert_eq!(q.white.first, " Garry");
        assert_eq!(q.white.elo, 2450);
        assert_eq!(q.black.last, "Karpov");
        assert_eq!(q.black.elo, 2500);
        assert_eq!(q.event, "Linares");
        assert_eq!(q.site, "Wijk aan Zee");
        assert_eq!(q.date.year(), 1999);
        assert_eq!(q.result, 2);
        assert_eq!(q.eco.pgn().as_deref(), Some("D37"));
    }

    #[test]
    fn chessbase_text_is_what_chessbase_writes() {
        let q =
            Quotation::parse_classic(&classic("Kasparov, Garry", "Karpov, Anatoly", "Linares")).expect("the layout");
        assert_eq!(q.chessbase_text(), "1-0 Kasparov,G (2450)-Karpov,A (2500) Linares Wijk aan Zee 1999 (1)");
    }

    #[test]
    fn a_truncated_quotation_is_not_decoded() {
        assert!(Quotation::parse_classic(&[0x60, 0, 0, 0]).is_none());
        assert!(Quotation::parse_classic(&[]).is_none());
    }

    /// A 2CBH quotation in the shape real records use: the names, event and
    /// site, the date and type byte, the quoted game's source title,
    /// publisher and annotator (empty in Mega Database 2026, filled in 2027),
    /// the ratings, result and rounds, a self-sized block, and a set-up board
    /// with two quoted moves.
    fn v2(source: &str, publisher: &str, annotator: &str, block_length: i32) -> Vec<u8> {
        let string = |d: &mut Vec<u8>, s: &str| {
            d.push(s.len() as u8 + 1);
            d.extend_from_slice(s.as_bytes());
            d.push(0);
        };
        let mut d = vec![1, 2, 0, 0, 0, 0, 0, 0, 0, 0];
        for s in ["Kasparov", "Garry", "Sveshnikov", "Evgeny", "Podolsk", "Match"] {
            string(&mut d, s);
        }
        d.extend_from_slice(&(1996i32 << 9).to_le_bytes());
        d.extend_from_slice(&[0x05, 0, 0, 0, 0, 0, 0, 0]); // type byte, then unknown
        string(&mut d, source);
        string(&mut d, publisher);
        d.extend_from_slice(&[0u8; 10]);
        string(&mut d, annotator);
        let mut fields = [0u8; 25];
        fields[0..2].copy_from_slice(&2785u16.to_le_bytes()); // white's rating
        fields[2..4].copy_from_slice(&2560u16.to_le_bytes()); // black's rating
        fields[6] = 2; // 1-0
        fields[15] = 3; // round
        fields[16] = 1; // subround
        d.extend_from_slice(&fields);
        d.extend_from_slice(&block_length.to_le_bytes());
        d.extend_from_slice(b"FIDE\0\0");
        d.push(0x00); // setup board flag
        let mut board = [0u8; 64];
        board[0] = 0x05;
        board[63] = 0x0d;
        d.extend_from_slice(&board);
        d.extend_from_slice(&[0x0f; 13]);
        d.extend_from_slice(&2i32.to_le_bytes());
        d.extend_from_slice(&[0x21, 0x23, 0, 0, 0, 0x16, 0x14, 0, 0, 0]);
        d
    }

    #[test]
    fn v2_quotation_with_setup_board_and_moves_decodes() {
        for (source, publisher, annotator) in [("", "", ""), ("CBM 059", "ChessBase", "Kasparov,Garry")] {
            let data = v2(source, publisher, annotator, 6);
            let qg = Quotation::parse_v2_with_moves(&data).expect(annotator);
            let q = &qg.header;
            assert_eq!((q.white.last.as_str(), q.black.last.as_str()), ("Kasparov", "Sveshnikov"), "{annotator:?}");
            assert_eq!(
                (q.white.elo, q.black.elo, q.result, q.round, q.subround),
                (2785, 2560, 2, 3, 1),
                "{annotator:?}"
            );
            assert_eq!((q.date.year(), q.kind), (1996, 0x05));
            assert_eq!(qg.setup_board.unwrap()[0], 0x05);
            assert_eq!(qg.setup_state.unwrap(), [0x0f; 13]);
            assert_eq!(qg.moves, [[0x21, 0x23, 0, 0, 0], [0x16, 0x14, 0, 0, 0]]);
            assert_eq!(Quotation::parse_v2(&data).as_ref(), Some(q));
            assert_eq!(q.chessbase_text(), "1-0 Kasparov,G (2785)-Sveshnikov,E (2560) Match Podolsk 1996 (3.1)");
            let mut full_text = String::new();
            assert_eq!(Quotation::parse_v2_chessbase_text_into(&data, &mut full_text), Some(true));
            let expected_full = if source.is_empty() {
                "1-0 Kasparov,G (2785)-Sveshnikov,E (2560) Match Podolsk 1996 (3.1)"
            } else {
                "1-0 Kasparov,G (2785)-Sveshnikov,E (2560) Match Podolsk 1996 (3.1) CBM 059 [Kasparov,G]"
            };
            assert_eq!(full_text, expected_full);
        }
    }

    #[test]
    fn v2_quotation_text_formats_source_and_plain_or_split_annotator() {
        let mut out = String::new();
        let source_only = v2("EXT 2020", "ChessBase", "", 6);
        assert_eq!(Quotation::parse_v2_chessbase_text_into(&source_only, &mut out), Some(true));
        assert_eq!(out, "1-0 Kasparov,G (2785)-Sveshnikov,E (2560) Match Podolsk 1996 (3.1) EXT 2020");

        let plain_ann = v2("EXT 2010", "ChessBase", "ChessBase II", 6);
        assert_eq!(Quotation::parse_v2_chessbase_text_into(&plain_ann, &mut out), Some(true));
        assert_eq!(out, "1-0 Kasparov,G (2785)-Sveshnikov,E (2560) Match Podolsk 1996 (3.1) EXT 2010 [ChessBase II]");
    }

    fn unnamed_v2(block_length: i32, flag: u8, moves: &[[u8; 5]], trailing_zeros: bool) -> Vec<u8> {
        let mut d = vec![1, 2, 0, 0, 0, 1, 0, 0, 0, 0];
        for _ in 0..6 {
            d.extend([1, 0]);
        }
        d.extend([0u8; 12]);
        d.extend([1, 0, 1, 0]); // empty source, publisher
        d.extend([0u8; 10]);
        d.extend([1, 0]); // empty annotator
        d.extend([0u8; 25]);
        d.extend(block_length.to_le_bytes());
        d.extend(b"FIDE");
        d.push(flag);
        if flag == 0x00 {
            d.extend([0u8; 64 + 13]);
        } else {
            d.extend([0u8; 2]);
        }
        d.extend((moves.len() as i32).to_le_bytes());
        for m in moves {
            d.extend(m);
        }
        if trailing_zeros {
            d.extend([0u8; 4]);
        }
        d
    }

    #[test]
    fn v2_unnamed_1_2_payload_is_omitted_only_when_structurally_valid() {
        let moves = [[0x21, 0x23, 0, 0, 0], [0x16, 0x14, 0, 0, 0]];
        for trailing_zeros in [false, true] {
            let valid = unnamed_v2(4, 0x01, &moves, trailing_zeros);
            let mut out = String::from("stale");
            assert_eq!(Quotation::parse_v2_chessbase_text_into(&valid, &mut out), Some(false));
            assert!(out.is_empty());
        }

        // Truncated right after the six empty strings must be rejected.
        let mut header_only = vec![1, 2, 0, 0, 0, 1, 0, 0, 0, 0];
        for _ in 0..6 {
            header_only.extend([1, 0]);
        }
        let mut out = String::new();
        assert_eq!(Quotation::parse_v2_chessbase_text_into(&header_only, &mut out), None);

        // Truncated inside the names, inside the tail, or inside the move list must be rejected.
        let truncated_names = vec![1, 2, 0, 0, 0, 1, 0, 0, 0, 0, 5, b'A'];
        assert_eq!(Quotation::parse_v2_chessbase_text_into(&truncated_names, &mut out), None);
        let full = unnamed_v2(4, 0x01, &moves, false);
        assert_eq!(Quotation::parse_v2_chessbase_text_into(&full[..full.len() - 1], &mut out), None);
        assert_eq!(Quotation::parse_v2_chessbase_text_into(&full[..header_only.len() + 12], &mut out), None);

        // Negative or oversized self-sized block lengths must be rejected.
        for bad_block in [-1, i32::MAX, 4096] {
            let invalid = unnamed_v2(bad_block, 0x01, &moves, true);
            assert_eq!(Quotation::parse_v2_chessbase_text_into(&invalid, &mut out), None, "block {bad_block}");
        }

        // Invalid position flag must be rejected.
        let bad_flag = unnamed_v2(4, 0x02, &moves, true);
        assert_eq!(Quotation::parse_v2_chessbase_text_into(&bad_flag, &mut out), None);
    }

    #[test]
    fn v2_quotation_with_invalid_self_sized_block_has_no_decodable_moves() {
        for declared in [-1, i32::MAX] {
            let invalid = v2("Example source", "Publisher", "Annotator", declared);
            assert!(Quotation::parse_v2(&invalid).is_some(), "the quotation header is intact");
            assert!(Quotation::parse_v2_with_moves(&invalid).is_none(), "length {declared}");
        }
    }

    #[test]
    fn v2_quotation_cut_short_keeps_its_names() {
        let full = v2("CBM 059", "ChessBase", "Kasparov,Garry", 6);
        // Cut inside the annotator (the 127 bytes after it, plus three): the
        // names and date stay, the fields after the annotator are unknown, and
        // there are no moves to read.
        let cut = &full[..full.len() - 130];
        let q = Quotation::parse_v2(cut).expect("names and date");
        assert_eq!((q.white.last.as_str(), q.date.year()), ("Kasparov", 1996));
        assert_eq!((q.white.elo, q.result, q.round), (0, 3, 0));
        assert!(Quotation::parse_v2_with_moves(cut).is_none());
    }
}
