use super::{Count, ParseError, PawnFlags, SideMaterial};

fn error(what: &'static str, text: &str) -> ParseError {
    ParseError { what, text: text.to_owned() }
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
