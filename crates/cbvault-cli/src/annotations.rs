//! The "Annotations" page of ChessBase's search dialog, as `cbvault search` options.
//!
//! Each box becomes an existing shared ChessDB annotation predicate; this module only
//! reads the options and builds the canonical expression. Boxes the shared contract
//! cannot express are refused as unsupported, never guessed.

use cbvault::query::{TextMatch, contracts as q};
use q::annotation::{Criterion, Kind, Predicate, Scope};
use q::{Expr, RecordAtom};

pub(crate) const USAGE: &str = "annotations (the \"Annotations\" page; reads the annotations of the games kept above):
  --annotation-text TEXT                Text1/Text2: a stored text annotation contains TEXT
                                        (give it twice for Text2; either text matches)
  --whole-word                          the texts must stand alone as words
  --symbols SYMBOL                      a commentary symbol: ! ? !! ?? !? ?! = += =+ +/- -/+ +- -+
                                        (also ⩲ ⩱ ± ∓ ∞ and $N for a NAG number)
  --annotations BOXES                   comma-separated presence boxes: colours, training,
                                        multimedia, pawn-structure, piece-path, critical,
                                        any-text, any-symbols";

/// Parser-local state for the page.
#[derive(Default)]
pub(crate) struct AnnotationArgs {
    texts: Vec<String>,
    whole_word: bool,
    symbol: Option<u16>,
    boxes: Vec<PresenceBox>,
}

/// A presence box: one annotation kind, or "Colours" (squares or arrows).
enum PresenceBox {
    Colours,
    Kind(Kind),
}

impl AnnotationArgs {
    pub(crate) fn add_text(&mut self, text: String) -> Result<(), q::QueryError> {
        if self.texts.len() == 2 {
            return Err(q::QueryError::Invalid("--annotation-text takes at most two texts (Text1 and Text2)"));
        }
        if text.trim().is_empty() {
            return Err(q::QueryError::Invalid("--annotation-text needs a non-blank text"));
        }
        self.texts.push(text);
        Ok(())
    }

    pub(crate) fn whole_word(&mut self) {
        self.whole_word = true;
    }

    pub(crate) fn symbols(&mut self, text: &str) -> Result<(), q::QueryError> {
        let first = text.trim();
        if first.is_empty() {
            return Err(q::QueryError::Invalid("--symbols needs a symbol"));
        }
        if first.contains(',') || first.chars().any(char::is_whitespace) || self.symbol.is_some() {
            return Err(q::QueryError::Invalid("--symbols takes one symbol: how several combine is not established"));
        }
        self.symbol = Some(nag(first).ok_or(q::QueryError::Invalid("unknown commentary symbol"))?);
        Ok(())
    }

    pub(crate) fn boxes(&mut self, text: &str) -> Result<(), q::QueryError> {
        // Do not turn an empty or malformed restriction into an unrestricted search.
        for item in text.split(',').map(str::trim) {
            if item.is_empty() {
                return Err(q::QueryError::Invalid("empty --annotations box"));
            }
            let presence = match item {
                "colours" | "colors" => PresenceBox::Colours,
                "training" => PresenceBox::Kind(Kind::Training),
                "multimedia" => PresenceBox::Kind(Kind::Multimedia),
                "pawn-structure" => PresenceBox::Kind(Kind::PawnStructure),
                "piece-path" => PresenceBox::Kind(Kind::PiecePath),
                "critical" => PresenceBox::Kind(Kind::CriticalPosition),
                "any-text" => PresenceBox::Kind(Kind::Text),
                "any-symbols" => PresenceBox::Kind(Kind::Symbol),
                "critical-opening" => return Err(unsupported("unsupported --annotations box critical-opening")),
                "critical-middlegame" => return Err(unsupported("unsupported --annotations box critical-middlegame")),
                "critical-endgame" => return Err(unsupported("unsupported --annotations box critical-endgame")),
                "variations" => return Err(unsupported("unsupported --annotations box variations")),
                "position" => return Err(unsupported("unsupported --annotations box position")),
                "960" => return Err(unsupported("unsupported --annotations box 960")),
                "deleted" => return Err(unsupported("unsupported --annotations box deleted")),
                _ => return Err(q::QueryError::Invalid("unknown --annotations box")),
            };
            self.boxes.push(presence);
        }
        Ok(())
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.texts.is_empty() && !self.whole_word && self.symbol.is_none() && self.boxes.is_empty()
    }

    /// The page's expression: every filled box must hold.
    #[inline(never)]
    pub(crate) fn compile(self) -> Result<Expr<RecordAtom>, q::QueryError> {
        if self.whole_word && self.texts.is_empty() {
            return Err(q::QueryError::Invalid("--whole-word needs --annotation-text"));
        }
        let mut terms = Vec::new();
        if !self.texts.is_empty() {
            let whole = self.whole_word;
            let texts = self.texts.into_iter().map(|t| {
                atom(if whole {
                    Criterion::WholeWord(t)
                } else {
                    Criterion::Text { value: t, mode: TextMatch::Contains }
                })
            });
            terms.push(one_or(texts.collect(), Expr::Any));
        }
        if let Some(s) = self.symbol {
            terms.push(atom(Criterion::Symbol(s)));
        }
        for b in self.boxes {
            terms.push(match b {
                PresenceBox::Colours => {
                    atom(Criterion::Kind(Kind::ColoredSquare)).or(atom(Criterion::Kind(Kind::ColoredArrow)))
                }
                PresenceBox::Kind(k) => atom(Criterion::Kind(k)),
            });
        }
        Ok(one_or(terms, Expr::All))
    }
}

fn unsupported(box_name: &'static str) -> q::QueryError {
    q::QueryError::Unsupported(box_name)
}

/// A lone term as itself; several joined by `join` (`Expr::Any` or `Expr::All`).
fn one_or(mut terms: Vec<Expr<RecordAtom>>, join: fn(Vec<Expr<RecordAtom>>) -> Expr<RecordAtom>) -> Expr<RecordAtom> {
    if terms.len() == 1 { terms.pop().unwrap_or(Expr::True) } else { join(terms) }
}

fn atom(criterion: Criterion) -> Expr<RecordAtom> {
    Expr::atom(RecordAtom::Annotation(Predicate::new(Scope::Any, criterion)))
}

/// The NAG of a typed commentary symbol, from the PGN standard's NAG table.
fn nag(symbol: &str) -> Option<u16> {
    if let Some(n) = symbol.strip_prefix('$') {
        return (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .then(|| n.parse::<u16>().ok())
            .flatten()
            .filter(|&n| n != 0);
    }
    Some(match symbol {
        "!" => 1,
        "?" => 2,
        "!!" => 3,
        "??" => 4,
        "!?" => 5,
        "?!" => 6,
        "=" => 10,
        "∞" => 13,
        "+=" | "⩲" => 14,
        "=+" | "⩱" => 15,
        "+/-" | "±" => 16,
        "-/+" | "∓" => 17,
        "+-" => 18,
        "-+" => 19,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symbols_map_to_pgn_nags() {
        assert_eq!(nag("!!"), Some(3));
        assert_eq!(nag("+-"), Some(18));
        assert_eq!(nag("$146"), Some(146));
        assert_eq!(nag("$0"), None);
        assert_eq!(nag("!!!"), None);
        for (spelling, expected) in [
            ("!", 1),
            ("?", 2),
            ("!!", 3),
            ("??", 4),
            ("!?", 5),
            ("?!", 6),
            ("=", 10),
            ("∞", 13),
            ("+=", 14),
            ("⩲", 14),
            ("=+", 15),
            ("⩱", 15),
            ("+/-", 16),
            ("±", 16),
            ("-/+", 17),
            ("∓", 17),
            ("+-", 18),
            ("-+", 19),
            ("$1", 1),
            ("$65535", 65535),
        ] {
            assert_eq!(nag(spelling), Some(expected), "{spelling}");
        }
        for malformed in ["", "$", "$65536", "$-1", "$+1", "$abc", "!!!"] {
            assert_eq!(nag(malformed), None, "{malformed}");
        }
    }

    #[test]
    fn unsupported_boxes_are_refused() {
        let mut a = AnnotationArgs::default();
        let error = a.boxes("critical-endgame").unwrap_err();
        assert!(matches!(error, q::QueryError::Unsupported("unsupported --annotations box critical-endgame")));
        assert!(a.boxes("nonsense").unwrap_err().to_string().contains("unknown"));
        for malformed in ["", " ", ",", ",training", "training,", "training,,any-text"] {
            let error = AnnotationArgs::default().boxes(malformed).unwrap_err();
            assert!(matches!(error, q::QueryError::Invalid(_)));
        }
    }

    #[test]
    fn texts_are_limited_and_blank_is_refused() {
        let mut a = AnnotationArgs::default();
        a.add_text("one".into()).unwrap();
        a.add_text("two".into()).unwrap();
        assert!(a.add_text("three".into()).is_err());
        assert!(AnnotationArgs::default().add_text(" ".into()).is_err());
    }

    fn compiled(build: impl FnOnce(&mut AnnotationArgs)) -> Expr<RecordAtom> {
        let mut a = AnnotationArgs::default();
        build(&mut a);
        a.compile().unwrap()
    }

    fn text(value: &str) -> Expr<RecordAtom> {
        atom(Criterion::Text { value: value.into(), mode: TextMatch::Contains })
    }

    #[test]
    fn each_box_compiles_to_its_exact_expression() {
        assert_eq!(compiled(|a| a.add_text("dramatic".into()).unwrap()), text("dramatic"));
        assert_eq!(
            compiled(|a| {
                a.add_text("one".into()).unwrap();
                a.add_text("two".into()).unwrap();
            }),
            Expr::Any(vec![text("one"), text("two")])
        );
        assert_eq!(
            compiled(|a| {
                a.add_text("dramatic".into()).unwrap();
                a.whole_word();
            }),
            atom(Criterion::WholeWord("dramatic".into()))
        );
        assert_eq!(compiled(|a| a.symbols("!!").unwrap()), atom(Criterion::Symbol(3)));
        let kind = |k| atom(Criterion::Kind(k));
        assert_eq!(compiled(|a| a.boxes("colours").unwrap()), kind(Kind::ColoredSquare).or(kind(Kind::ColoredArrow)));
        for (name, k) in [
            ("training", Kind::Training),
            ("multimedia", Kind::Multimedia),
            ("pawn-structure", Kind::PawnStructure),
            ("piece-path", Kind::PiecePath),
            ("critical", Kind::CriticalPosition),
            ("any-text", Kind::Text),
            ("any-symbols", Kind::Symbol),
        ] {
            assert_eq!(compiled(|a| a.boxes(name).unwrap()), kind(k), "{name}");
        }
        assert_eq!(
            compiled(|a| {
                a.add_text("x".into()).unwrap();
                a.symbols("?").unwrap();
                a.boxes("training,any-text").unwrap();
            }),
            Expr::All(vec![text("x"), atom(Criterion::Symbol(2)), kind(Kind::Training), kind(Kind::Text)])
        );
        let mut alone = AnnotationArgs::default();
        alone.whole_word();
        assert!(alone.compile().is_err());
    }

    #[test]
    fn several_symbols_are_refused() {
        assert!(AnnotationArgs::default().symbols("!! +-").is_err());
    }
}
