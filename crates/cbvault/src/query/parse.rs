//! The text forms of the dialog's fields, as a user types them: `2020-2026.11`,
//! `A00-E99/99`, `2500-3500`, `0-22`, and a board of the "Position" page:
//! `Kg1 Rf1 Pf2g2h2 bh7`, and a side of the "Material" page: `Q0 R1 P0..8`.

use std::str::FromStr;

use gigachess::{Color, Role};

use super::{Count, DateRange, EcoCode, EcoRange, Fragment, Man, PartialDate, PawnFlags, SideMaterial};
use crate::bridge::Range;

/// A field whose text could not be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    /// What was being read.
    pub what: &'static str,
    /// The text that was given.
    pub text: String,
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "cannot read {} from {:?}", self.what, self.text)
    }
}

impl std::error::Error for ParseError {}

fn error(what: &'static str, text: &str) -> ParseError {
    ParseError { what, text: text.to_owned() }
}

/// `low-high`, `low-`, `-high` or a single value, split on the first `-`.
fn split_range(text: &str) -> (&str, &str) {
    match text.split_once('-') {
        Some((a, b)) => (a.trim(), b.trim()),
        None => (text.trim(), text.trim()),
    }
}

impl FromStr for PartialDate {
    type Err = ParseError;

    /// `2026`, `2026.11` or `2026.11.03`.
    fn from_str(text: &str) -> Result<PartialDate, ParseError> {
        let bad = || error("a date (year[.month[.day]])", text);
        let mut parts = text.trim().split('.');
        let year: u16 = parts.next().and_then(|y| y.parse().ok()).filter(|y| *y > 0).ok_or_else(bad)?;
        let month = match parts.next() {
            Some(m) => Some(m.parse::<u8>().ok().filter(|m| (1..=12).contains(m)).ok_or_else(bad)?),
            None => None,
        };
        let day = match parts.next() {
            Some(d) => Some(d.parse::<u8>().ok().filter(|d| (1..=31).contains(d)).ok_or_else(bad)?),
            None => None,
        };
        if parts.next().is_some() {
            return Err(bad());
        }
        let date = PartialDate { year, month, day };
        if !date.valid() {
            return Err(bad());
        }
        Ok(date)
    }
}

impl FromStr for DateRange {
    type Err = ParseError;

    /// `2020-2026.11`, `2020-`, `-2026` or `2026`.
    fn from_str(text: &str) -> Result<DateRange, ParseError> {
        let (a, b) = split_range(text);
        let end = |t: &str| if t.is_empty() { Ok(None) } else { t.parse().map(Some) };
        let range = DateRange { from: end(a)?, to: end(b)? };
        if range.from.is_none() && range.to.is_none() {
            return Err(error("a date range", text));
        }
        Ok(range)
    }
}

impl FromStr for EcoCode {
    type Err = ParseError;

    /// `B20` or `B20/03`.
    fn from_str(text: &str) -> Result<EcoCode, ParseError> {
        let bad = || error("an ECO code (A00-E99, optionally /sub)", text);
        let (code, sub) = match text.trim().split_once('/') {
            Some((c, s)) => (c, Some(s.parse::<u8>().ok().filter(|s| *s < 128).ok_or_else(bad)?)),
            None => (text.trim(), None),
        };
        let bytes = code.as_bytes();
        if bytes.len() != 3 || !bytes[1].is_ascii_digit() || !bytes[2].is_ascii_digit() {
            return Err(bad());
        }
        let letter = match bytes[0].to_ascii_uppercase() {
            l @ b'A'..=b'E' => u16::from(l - b'A'),
            _ => return Err(bad()),
        };
        let code = letter * 100 + u16::from(bytes[1] - b'0') * 10 + u16::from(bytes[2] - b'0');
        Ok(EcoCode { code, sub })
    }
}

impl FromStr for EcoRange {
    type Err = ParseError;

    /// `A00-E99/99`, or one code for that code alone.
    fn from_str(text: &str) -> Result<EcoRange, ParseError> {
        let (a, b) = split_range(text);
        let from = if a.is_empty() { EcoCode { code: 0, sub: None } } else { a.parse()? };
        let to = if b.is_empty() { EcoCode { code: 499, sub: None } } else { b.parse()? };
        Ok(EcoRange { from, to })
    }
}

/// A numeric range as typed: `2500-3500`, `2500-`, `-22` or `40`.
pub fn parse_range(text: &str) -> Result<Range, ParseError> {
    let bad = || error("a numeric range (low-high)", text);
    let (a, b) = split_range(text);
    let end = |t: &str| if t.is_empty() { Ok(None) } else { t.parse::<i32>().map(Some).map_err(|_| bad()) };
    match (end(a)?, end(b)?) {
        (Some(low), Some(high)) => Ok(Range::new(low, high)),
        (Some(low), None) => Ok(Range::at_least(low)),
        (None, Some(high)) => Ok(Range::at_most(high)),
        (None, None) => Err(bad()),
    }
}

/// A board of the "Position" page as typed: men separated by spaces or commas,
/// each a letter and one or more squares. `K Q R B N P` are White's pieces,
/// `k q r b n p` Black's, and `X` / `x` the jokers (any white / any black man):
/// `Kg1 Rf1 Pf2g2h2 bh7 xe5`. A square may be named more than once, for the
/// alternatives of an "Or" board or the men an "Exclude" board rules out.
pub fn parse_fragment(text: &str) -> Result<Fragment, ParseError> {
    let bad = || error("a board (letter and squares, such as Kg1 Pf2g2h2)", text);
    let mut men = Vec::new();
    for token in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|t| !t.is_empty()) {
        let mut chars = token.chars();
        let letter = chars.next().ok_or_else(bad)?;
        let colour = if letter.is_ascii_uppercase() { Color::White } else { Color::Black };
        let man = match letter.to_ascii_uppercase() {
            'K' => Man::Piece(colour, Role::King),
            'Q' => Man::Piece(colour, Role::Queen),
            'R' => Man::Piece(colour, Role::Rook),
            'B' => Man::Piece(colour, Role::Bishop),
            'N' => Man::Piece(colour, Role::Knight),
            'P' => Man::Piece(colour, Role::Pawn),
            'X' => Man::Any(colour),
            _ => return Err(bad()),
        };
        let squares = chars.as_str().as_bytes();
        if squares.is_empty() || squares.len() % 2 != 0 {
            return Err(bad());
        }
        for pair in squares.chunks(2) {
            let (file, rank) = (pair[0].to_ascii_lowercase(), pair[1]);
            if !(b'a'..=b'h').contains(&file) || !(b'1'..=b'8').contains(&rank) {
                return Err(bad());
            }
            men.push(((rank - b'1') * 8 + (file - b'a'), man));
        }
    }
    if men.is_empty() {
        return Err(bad());
    }
    Ok(Fragment { men })
}

/// One side of the "Material" page as typed: a letter and a count or a range
/// per box, separated by spaces or commas. `Q R B N P` are the pieces and
/// pawns, `M` the minor pieces and `T` the total (king and pieces). A count is `n`, `n..m`,
/// `n..` or `..m`; it may be negative, for Black under "Difference":
/// `Q0 R1 M0 P0..8`, `R-1 P1`.
pub fn parse_material_side(text: &str) -> Result<SideMaterial, ParseError> {
    let bad = || error("material (letter and count, such as Q0 R1 P0..8)", text);
    let mut side = SideMaterial::default();
    let mut any = false;
    for token in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|t| !t.is_empty()) {
        let mut chars = token.chars();
        let letter = chars.next().ok_or_else(bad)?.to_ascii_uppercase();
        let number = |t: &str, open: i8| if t.is_empty() { Ok(open) } else { t.parse::<i8>().map_err(|_| bad()) };
        let rest = chars.as_str();
        let count = match rest.split_once("..") {
            Some((a, b)) => Count { min: number(a, i8::MIN)?, max: number(b, i8::MAX)? },
            None => Count::exactly(number(rest, 0).ok().filter(|_| !rest.is_empty()).ok_or_else(bad)?),
        };
        let slot = match letter {
            'Q' => &mut side.queens,
            'R' => &mut side.rooks,
            'B' => &mut side.bishops,
            'N' => &mut side.knights,
            'P' => &mut side.pawns,
            'M' => &mut side.minors,
            'T' => &mut side.total,
            _ => return Err(bad()),
        };
        if slot.replace(count).is_some() {
            return Err(bad());
        }
        any = true;
    }
    if !any {
        return Err(bad());
    }
    Ok(side)
}

/// The pawn boxes of one side as typed: names separated by commas or spaces,
/// each optionally negated with `!`: `doubled,!passed,isolated`.
pub fn parse_pawn_flags(text: &str) -> Result<PawnFlags, ParseError> {
    let bad = || error("pawn boxes (doubled, passed, connected, isolated, backward, each maybe with !)", text);
    let mut flags = PawnFlags::default();
    let mut any = false;
    for token in text.split(|c: char| c.is_whitespace() || c == ',' || c == ';').filter(|t| !t.is_empty()) {
        let (want, name) = match token.strip_prefix('!') {
            Some(name) => (false, name),
            None => (true, token),
        };
        let slot = match name.to_ascii_lowercase().as_str() {
            "doubled" => &mut flags.doubled,
            "passed" => &mut flags.passed,
            "connected" => &mut flags.connected,
            "isolated" => &mut flags.isolated,
            "backward" => &mut flags.backward,
            _ => return Err(bad()),
        };
        if slot.replace(want).is_some() {
            return Err(bad());
        }
        any = true;
    }
    if !any {
        return Err(bad());
    }
    Ok(flags)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boards_read_with_pieces_jokers_and_several_squares() {
        let f = parse_fragment("Kg1, Pf2g2h2 bh7 xe5").unwrap();
        assert_eq!(f, parse_fragment("Kg1,\tPf2g2h2\nbh7;xe5").unwrap());
        assert_eq!(f.men.len(), 6);
        assert_eq!(f.men[0], (6, Man::Piece(Color::White, Role::King)));
        assert_eq!(f.men[3], (15, Man::Piece(Color::White, Role::Pawn)));
        assert_eq!(f.men[4], (55, Man::Piece(Color::Black, Role::Bishop)));
        assert_eq!(f.men[5], (36, Man::Any(Color::Black)));
        for bad in ["", "Kg", "Ki1", "Zg1", "Kg9"] {
            assert!(parse_fragment(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn material_sides_and_pawn_boxes_read() {
        let side = parse_material_side("Q0 r1..2, P..8 M3.. T-1").unwrap();
        assert_eq!(side.queens, Some(Count::exactly(0)));
        assert_eq!(side.rooks, Some(Count { min: 1, max: 2 }));
        assert_eq!(side.pawns, Some(Count { min: i8::MIN, max: 8 }));
        assert_eq!(side.minors, Some(Count { min: 3, max: i8::MAX }));
        assert_eq!(side.total, Some(Count::exactly(-1)));
        assert_eq!(side.bishops, None);
        for bad in ["", "Q", "K1", "Qx", "Q1..x", "Q1 Q2"] {
            assert!(parse_material_side(bad).is_err(), "{bad}");
        }
        let flags = parse_pawn_flags("doubled,!passed Isolated").unwrap();
        assert_eq!(
            (flags.doubled, flags.passed, flags.isolated, flags.backward),
            (Some(true), Some(false), Some(true), None)
        );
        assert!(parse_pawn_flags("hanging").is_err());
        assert!(parse_pawn_flags("passed,!passed").is_err());
    }

    #[test]
    fn dates_read_with_one_two_or_three_parts() {
        let range: DateRange = "2020-2026.11".parse().unwrap();
        assert_eq!(range.from, Some(PartialDate { year: 2020, month: None, day: None }));
        assert_eq!(range.to, Some(PartialDate { year: 2026, month: Some(11), day: None }));
        assert_eq!("2026.11.03".parse::<PartialDate>().unwrap().day, Some(3));
        assert!("2026.13".parse::<PartialDate>().is_err());
        assert!("-".parse::<DateRange>().is_err());
    }

    #[test]
    fn eco_codes_read_with_and_without_sub_codes() {
        assert_eq!("b20".parse::<EcoCode>().unwrap(), EcoCode { code: 120, sub: None });
        assert_eq!("E99/99".parse::<EcoCode>().unwrap(), EcoCode { code: 499, sub: Some(99) });
        assert!("F00".parse::<EcoCode>().is_err());
        assert!("B2".parse::<EcoCode>().is_err());
        let range: EcoRange = "A00-E99/99".parse().unwrap();
        assert_eq!(range.from.code, 0);
        assert_eq!(range.to.sub, Some(99));
    }

    #[test]
    fn numeric_ranges_may_be_open_at_either_end() {
        assert!(parse_range("2500-3500").unwrap().contains(2600));
        assert!(parse_range("2500-").unwrap().contains(2900));
        assert!(!parse_range("-22").unwrap().contains(23));
        assert!(parse_range("40").unwrap().contains(40));
        assert!(parse_range("x").is_err());
    }
}
