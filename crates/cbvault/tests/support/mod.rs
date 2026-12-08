//! Test/benchmark fixture construction only. Every input lowers into the canonical query.
#![allow(dead_code, unused_imports)]
use cbvault::bridge::{Database, SearchContext};
use cbvault::query::Ending;
use cbvault::query::{MoveNumbering, NativeQueryError, NativeQuerySession, TextMatch, TimeControl, contracts as q};
use q::{Eligibility, Expr, Field, MetadataAtom, RatingRelation, RecordAtom, Score, TextField};
#[derive(Clone, Debug, Default)]
pub struct FixtureResults {
    pub white_wins: bool,
    pub black_wins: bool,
    pub draw: bool,
    pub both_lost: bool,
}
impl FixtureResults {
    fn values(&self) -> Vec<Score> {
        [
            (self.white_wins, Score::WhiteWin),
            (self.black_wins, Score::BlackWin),
            (self.draw, Score::Draw),
            (self.both_lost, Score::BothLost),
        ]
        .into_iter()
        .filter_map(|(yes, v)| yes.then_some(v))
        .collect()
    }
    fn is_empty(&self) -> bool {
        self.values().is_empty()
    }
}
#[derive(Clone, Debug, Default)]
pub struct FixtureEndings {
    pub mate: bool,
    pub stalemate: bool,
    pub check: bool,
}
impl FixtureEndings {
    fn values(&self) -> Vec<Ending> {
        [(self.mate, Ending::Mate), (self.stalemate, Ending::Stalemate), (self.check, Ending::Check)]
            .into_iter()
            .filter_map(|(yes, v)| yes.then_some(v))
            .collect()
    }
    fn is_empty(&self) -> bool {
        self.values().is_empty()
    }
}
#[derive(Clone, Copy, Debug)]
pub struct FixtureTextMatch(pub TextMatch);
#[derive(Debug, PartialEq, Eq)]
pub struct Observed {
    pub ids: Vec<u32>,
    pub replayed: u64,
}
pub fn search(db: &Database, fixture: &FixtureCriteria, threads: usize) -> Result<Observed, NativeQueryError> {
    run(db, fixture, &SearchContext::new(threads).unwrap(), 1, db.records(), None, q::Cancellation::default())
}
pub fn run(
    db: &Database,
    fixture: &FixtureCriteria,
    ctx: &SearchContext,
    from: u32,
    to: u32,
    retain: Option<usize>,
    cancel: q::Cancellation<'_>,
) -> Result<Observed, NativeQueryError> {
    let (ids, d) =
        NativeQuerySession::new(db)?.search_range(&fixture.clone().compile()?, ctx, from, to, retain, cancel)?;
    Ok(Observed { ids: ids.into_iter().map(|id| u32::try_from(id.0).unwrap()).collect(), replayed: d.replayed_records })
}
#[derive(Default, Clone, Debug)]
pub struct FixturePlayer {
    pub last: String,
    pub first: String,
}
impl FixturePlayer {
    pub fn parse(text: &str) -> Self {
        let (last, first) = text.split_once(',').unwrap_or((text, ""));
        Self { last: last.trim().into(), first: first.trim().into() }
    }
    fn blank(&self) -> bool {
        self.last.is_empty() && self.first.is_empty()
    }
    fn expression(&self, black: bool, mode: TextMatch) -> Expr<RecordAtom> {
        let (last, first) = if black {
            (TextField::BlackLastName, TextField::BlackFirstName)
        } else {
            (TextField::WhiteLastName, TextField::WhiteFirstName)
        };
        let mut terms = Vec::new();
        if !self.last.is_empty() {
            terms.push(text_atom(last, mode, &self.last));
        }
        if !self.first.is_empty() {
            terms.push(text_atom(first, mode, &self.first));
        }
        all(terms)
    }
}
#[derive(Clone, Debug)]
pub struct FixturePosition {
    pub look_for: cbvault::query::Fragment,
    pub or: cbvault::query::Fragment,
    pub exclude: cbvault::query::Fragment,
    pub mirror_horizontal: bool,
    pub mirror_vertical: bool,
    pub first: u16,
    pub last: u16,
    pub length: u16,
    pub numbering: MoveNumbering,
    pub include_variations: bool,
    pub sacrifice: bool,
}
impl Default for FixturePosition {
    fn default() -> Self {
        Self {
            look_for: Default::default(),
            or: Default::default(),
            exclude: Default::default(),
            mirror_horizontal: false,
            mirror_vertical: false,
            first: 1,
            last: 40,
            length: 1,
            numbering: MoveNumbering::Fen,
            include_variations: false,
            sacrifice: false,
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub enum FixtureEloMode {
    One,
    Both,
    Average,
}
#[derive(Clone, Debug)]
pub struct FixtureElo {
    pub range: q::Range,
    pub mode: FixtureEloMode,
}
#[derive(Clone, Debug)]
pub enum FixtureEloDifference {
    AtMost(i32),
    AtLeast(i32),
}
#[derive(Clone, Debug)]
pub struct FixtureAnyText {
    pub text: String,
    pub negate: bool,
}
#[derive(Clone, Debug)]
pub struct FixtureCriteria {
    pub white: FixturePlayer,
    pub black: FixturePlayer,
    pub ignore_colours: bool,
    pub wins_only: bool,
    pub names_match: TextMatch,
    pub texts_match: FixtureTextMatch,
    pub tournament: Option<String>,
    pub annotator: Option<String>,
    pub date: q::DateRange,
    pub eco: Option<q::EcoRange>,
    pub moves: Option<q::Range>,
    pub elo: Option<FixtureElo>,
    pub elo_difference: Option<FixtureEloDifference>,
    pub results: FixtureResults,
    pub endings: FixtureEndings,
    pub text_records: bool,
    pub record_scope: Eligibility,
    pub any_text: Option<FixtureAnyText>,
    pub time_control: Option<TimeControl>,
    pub position: Option<FixturePosition>,
}
impl Default for FixtureCriteria {
    fn default() -> Self {
        Self {
            white: Default::default(),
            black: Default::default(),
            ignore_colours: false,
            wins_only: false,
            names_match: TextMatch::Prefix,
            texts_match: FixtureTextMatch(TextMatch::Contains),
            tournament: None,
            annotator: None,
            date: Default::default(),
            eco: None,
            moves: None,
            elo: None,
            elo_difference: None,
            results: Default::default(),
            endings: Default::default(),
            text_records: false,
            record_scope: Eligibility::Games,
            any_text: None,
            time_control: None,
            position: None,
        }
    }
}
fn all(mut v: Vec<Expr<RecordAtom>>) -> Expr<RecordAtom> {
    match v.len() {
        0 => Expr::True,
        1 => v.pop().unwrap(),
        _ => Expr::All(v),
    }
}
fn meta(a: MetadataAtom) -> Expr<RecordAtom> {
    Expr::atom(RecordAtom::Metadata(a))
}
fn text_atom(field: TextField, mode: TextMatch, value: &str) -> Expr<RecordAtom> {
    meta(MetadataAtom::Text { field, mode, value: value.to_owned() })
}
fn known_text(field: TextField, mode: TextMatch, value: &str) -> Expr<RecordAtom> {
    // CLI "not any text" explicitly includes missing fields as nonmatches.
    meta(MetadataAtom::Present(Field::Text(field))).and(text_atom(field, mode, value))
}
fn numeric(field: Field, range: q::Range) -> Result<Expr<RecordAtom>, q::QueryError> {
    let bound =
        |x: Option<i32>| x.map(u32::try_from).transpose().map_err(|_| q::QueryError::Invalid("negative numeric bound"));
    let (min, max) = (bound(range.from)?, bound(range.to)?);
    Ok(meta(match field {
        Field::Rating(side, kind) => MetadataAtom::Rating { side, kind, min, max },
        Field::ReportedCount(unit) => MetadataAtom::ReportedCount { unit, min, max },
        _ => return Err(q::QueryError::Invalid("numeric field")),
    }))
}
impl FixtureCriteria {
    pub fn compile(self) -> Result<q::Query, q::QueryError> {
        if self.wins_only && self.white.blank() {
            return Err(q::QueryError::Invalid("wins only needs a White player"));
        }
        let mut terms = Vec::new();
        let scope = if self.text_records {
            if self.record_scope != Eligibility::Games
                || !self.white.blank()
                || !self.black.blank()
                || self.ignore_colours
                || self.wins_only
                || self.tournament.is_some()
                || self.annotator.is_some()
                || self.eco.is_some()
                || self.moves.is_some()
                || self.elo.is_some()
                || self.elo_difference.is_some()
                || !self.results.is_empty()
                || !self.endings.is_empty()
                || self.any_text.is_some()
                || self.time_control.is_some()
                || self.position.is_some()
            {
                return Err(q::QueryError::Invalid("guiding-text CLI search supports date only"));
            }
            Eligibility::GuidingTexts
        } else {
            self.record_scope
        };
        if !self.white.blank() || !self.black.blank() {
            let side = |swap| {
                let mut e =
                    self.white.expression(swap, self.names_match).and(self.black.expression(!swap, self.names_match));
                if self.wins_only {
                    e = e.and(meta(MetadataAtom::Score(if swap { Score::BlackWin } else { Score::WhiteWin })));
                }
                e
            };
            let direct = side(false);
            terms.push(if self.ignore_colours { direct.or(side(true)) } else { direct });
        }
        if let Some(t) = self.tournament {
            terms.push(text_atom(TextField::Event, self.texts_match.0, &t).or(text_atom(
                TextField::Site,
                self.texts_match.0,
                &t,
            )));
        }
        if let Some(t) = self.annotator {
            terms.push(text_atom(TextField::Annotator, self.texts_match.0, &t));
        }
        if self.date.from.is_some() || self.date.to.is_some() {
            terms.push(meta(MetadataAtom::Date(self.date)));
        }
        if let Some(r) = self.eco {
            terms.push(meta(MetadataAtom::EcoRange(r)));
        }
        if let Some(r) = self.moves {
            terms.push(numeric(Field::ReportedCount(q::CountUnit::FullMoves), r)?);
        }
        if let Some(elo) = self.elo {
            let w = numeric(Field::Rating(q::PlayerSide::White, q::RatingKind::ELO), elo.range)?;
            let b = numeric(Field::Rating(q::PlayerSide::Black, q::RatingKind::ELO), elo.range)?;
            terms.push(match elo.mode {
                FixtureEloMode::One => w.or(b),
                FixtureEloMode::Both => w.and(b),
                FixtureEloMode::Average => {
                    meta(MetadataAtom::RatingPair { relation: RatingRelation::Mean, range: elo.range })
                }
            });
        }
        if let Some(d) = self.elo_difference {
            let range = match d {
                FixtureEloDifference::AtMost(v) => q::Range::at_most(v),
                FixtureEloDifference::AtLeast(v) => q::Range::at_least(v),
            };
            terms.push(meta(MetadataAtom::RatingPair { relation: RatingRelation::AbsoluteDifference, range }));
        }
        if !self.results.is_empty() {
            terms.push(Expr::Any(self.results.values().into_iter().map(|r| meta(MetadataAtom::Score(r))).collect()));
        }
        if !self.endings.is_empty() {
            terms.push(Expr::Any(
                self.endings.values().into_iter().map(|e| Expr::atom(RecordAtom::Terminal(e))).collect(),
            ));
        }
        if let Some(t) = self.any_text {
            let e = Expr::Any(
                [
                    TextField::White,
                    TextField::Black,
                    TextField::Event,
                    TextField::Site,
                    TextField::Annotator,
                    TextField::Source,
                ]
                .into_iter()
                .map(|f| known_text(f, self.texts_match.0, &t.text))
                .collect(),
            );
            terms.push(if t.negate { e.negate() } else { e });
        }
        if let Some(t) = self.time_control {
            terms.push(meta(MetadataAtom::TimeControl(t)));
        }
        if let Some(p) = self.position {
            if p.sacrifice {
                return Err(q::QueryError::Unsupported("unqualified sacrifice semantics"));
            }
            let mut fragment = q::FragmentCondition::new(p.look_for);
            fragment.alternatives = p.or;
            fragment.exclude = p.exclude;
            fragment.mirror_horizontal = p.mirror_horizontal;
            fragment.mirror_vertical = p.mirror_vertical;
            let window = q::Window::new(
                p.first,
                p.last,
                p.length,
                p.numbering,
                if p.include_variations { q::VariationScope::AllVariations } else { q::VariationScope::Mainline },
            )?;
            terms.push(Expr::atom(RecordAtom::Exists(q::PositionSearch::new(
                Expr::atom(q::BoardAtom::Fragment(fragment)),
                window,
            )?)));
        }
        let q = q::Query::new(all(terms)).with_eligibility(scope);
        q.validate()?;
        Ok(q)
    }
}
