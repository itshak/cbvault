//! The "Manoeuvres" page of ChessBase's search dialog, as `cbvault search` options.

use cbvault::query::{Manoeuvre, contracts as q, parse_manoeuvre};

pub(crate) const USAGE: &str = "manoeuvres (the \"Manoeuvres\" page; replays the games kept by the other pages):
  --manoeuvre STEPS                     moves separated by ; in the notation of ChessBase's list,
                                        e.g. \"wB??h7xP+; bKg8h7xB; wN??g5\"
      a step is [~]SIDE PIECE FROM TO [xPIECE] [=PIECE] [BOXES]
      SIDE is w, b or a (either); PIECE is one of KQRBNP or ? (any); each character
      of a square may be ? or - (any), so ?3?3 is any move along the third rank;
      x? any capture, x0 no capture; =? any promotion; castling is the king's
      move, wKe1g1;
      BOXES is any of + check (mate too), ++ double check, # mate, $ stalemate,
      ! sacrifice: the exchange on the square loses a pawn or more, and themes,
      of which one is enough, by CBVault's own definitions:
        pin  pin                  frk  double attack       skw  skewer
        dis  discovered attack    rmv  remove defender     ovr  overworked piece
        dfl  deflection           dec  decoy               trp  trapped piece
        zwz  zwischenzug          bkr  back rank           clr  clearance
        prm  promotion            dem  demolition          ray  x-ray attack
        soh  loses material (the exchange or more)
      ~ the move does not follow within the length (only as the second of two
      ordered steps, without --manoeuvre-moves)
  --manoeuvre-moves N-M                 every step lies in these moves (default 0-200); a move
                                        has the number of the position after it: 4...h6 is 5
  --manoeuvre-length N                  at most N plies from the first step to the last (default 6)
  --manoeuvre-any-order                 the steps may come in any order, each a move of its own
  --manoeuvre-mirror                    also the same steps for the other side: wNg1f3 and bNg8f6
  --include-variations                  also search every variation, as one line from the start
                                        of the game (default main line only)

The Win (^) and Only move (:) boxes need an engine and are refused.";

/// Parser-local state for the page.
#[derive(Default)]
pub(crate) struct ManoeuvreArgs {
    steps: Option<String>,
    window: Option<(u32, u32)>,
    length: Option<u32>,
    any_order: bool,
    mirror: bool,
}

impl ManoeuvreArgs {
    pub(crate) fn steps(&mut self, text: String) -> Result<(), q::QueryError> {
        if self.steps.replace(text).is_some() {
            return Err(q::QueryError::Invalid("--manoeuvre may be given once; separate its steps with ;"));
        }
        Ok(())
    }

    pub(crate) fn window(&mut self, text: &str) -> Result<(), q::QueryError> {
        let bad = q::QueryError::Invalid("--manoeuvre-moves takes two move numbers, e.g. 5-40");
        let Some((first, last)) = text.split_once('-') else { return Err(bad) };
        let (Ok(first), Ok(last)) = (first.trim().parse(), last.trim().parse()) else { return Err(bad) };
        self.window = Some((first, last));
        Ok(())
    }

    pub(crate) fn length(&mut self, text: &str) -> Result<(), q::QueryError> {
        self.length =
            Some(text.parse().map_err(|_| q::QueryError::Invalid("--manoeuvre-length takes a number of plies"))?);
        Ok(())
    }

    pub(crate) fn any_order(&mut self) {
        self.any_order = true;
    }

    pub(crate) fn mirror(&mut self) {
        self.mirror = true;
    }

    pub(crate) fn is_given(&self) -> bool {
        self.steps.is_some()
    }

    /// The manoeuvre, or `None` when the page is not used.
    pub(crate) fn compile(self, include_variations: bool) -> Result<Option<Manoeuvre>, q::QueryError> {
        let Some(text) = self.steps else {
            if self.window.is_some() || self.length.is_some() || self.any_order || self.mirror {
                return Err(q::QueryError::Invalid("the --manoeuvre-... options need --manoeuvre"));
            }
            return Ok(None);
        };
        let mut m = Manoeuvre::new(parse_manoeuvre(&text)?);
        if let Some((first, last)) = self.window {
            (m.first, m.last) = (first, last);
        }
        m.length = self.length.unwrap_or(m.length);
        m.ordered = !self.any_order;
        m.mirror = self.mirror;
        m.include_variations = include_variations;
        m.validate()?;
        Ok(Some(m))
    }
}
