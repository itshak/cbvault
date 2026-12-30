//! The "Attacks" page of ChessBase's search dialog, as `cbvault search` options.

use cbvault::query::{AttackForce, Attacks, contracts as q};

pub(crate) const USAGE: &str = "attacks (the \"Attacks\" page; replays the games kept by the other pages):
  --attacked PIECE                      the man under attack: its side, w or b, its letter, one of
                                        QRBNP, and, if it must stand on one, its square: bN, bNe5
  --attacked-by MEN                     the men of the other side that attack it, one letter of
                                        KQRBNP each: RB, or RR for two rooks; a * is one more man
                                        of any kind: \"P**\" (quote the * for your shell)
  --defended-by MEN                     the men of its own side that defend it, in the same way
  --attack-exact                        no other attackers or defenders; without it the men given
                                        are a minimum
  --include-variations                  also search every variation (default main line only)

One position of the game must have everything on one man, the starting position included.
A pinned man counts, and so does one behind another that aims at the same square along the
same line. At least one of --attacked-by and --defended-by is needed.";

/// Parser-local state for the page.
#[derive(Default)]
pub(crate) struct AttackArgs {
    target: Option<Attacks>,
    attacked_by: Option<AttackForce>,
    defended_by: Option<AttackForce>,
    exact: bool,
}

fn once<T>(slot: &mut Option<T>, value: T, twice: &'static str) -> Result<(), q::QueryError> {
    match slot.replace(value) {
        Some(_) => Err(q::QueryError::Invalid(twice)),
        None => Ok(()),
    }
}

impl AttackArgs {
    pub(crate) fn target(&mut self, text: &str) -> Result<(), q::QueryError> {
        once(&mut self.target, Attacks::parse_target(text)?, "--attacked may be given once")
    }

    pub(crate) fn attacked_by(&mut self, text: &str) -> Result<(), q::QueryError> {
        once(&mut self.attacked_by, AttackForce::parse(text)?, "--attacked-by may be given once")
    }

    pub(crate) fn defended_by(&mut self, text: &str) -> Result<(), q::QueryError> {
        once(&mut self.defended_by, AttackForce::parse(text)?, "--defended-by may be given once")
    }

    pub(crate) fn exact(&mut self) {
        self.exact = true;
    }

    pub(crate) fn is_given(&self) -> bool {
        self.target.is_some()
    }

    /// The page, or `None` when it is not used.
    pub(crate) fn compile(self, include_variations: bool) -> Result<Option<Attacks>, q::QueryError> {
        let Some(mut page) = self.target else {
            if self.attacked_by.is_some() || self.defended_by.is_some() || self.exact {
                return Err(q::QueryError::Invalid("--attacked-by, --defended-by and --attack-exact need --attacked"));
            }
            return Ok(None);
        };
        page.attacked_by = self.attacked_by.unwrap_or_default();
        page.defended_by = self.defended_by.unwrap_or_default();
        page.exact = self.exact;
        page.include_variations = include_variations;
        page.validate()?;
        Ok(Some(page))
    }
}
