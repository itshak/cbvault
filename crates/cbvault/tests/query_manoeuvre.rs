//! The "Manoeuvres" search over generated classic and 2CBH databases: the
//! memberships measured in ChessBase over the same invented games, and random
//! game trees against a slow verifier written from the definition.

use cbvault::bridge::{Database, SearchContext};
use cbvault::query::{
    Manoeuvre, NativeQueryError, NativeQuerySession, Themes, contracts as q, move_themes, parse_manoeuvre,
};
use cbvault_fixtures::classic::{self, Builder, Tok};
use cbvault_fixtures::{TempDb, twocbh};
use gigachess::{Board, Color, Move, Role, Square};

/// Invented games: their name, FEN (empty: the usual start) and moves. `(` opens
/// an alternative to the next move, `)` ends a line.
const GAMES: [(&str, &str, &str); 24] = [
    ("Not-1", "", "e2e4 d7d5 e4d5 c7c6 d5c6 g7g6 c6b7 a7a6 b7c8n d8c8 d2d3 e7e6 a2a3 a6a5"),
    ("Not-2", "", "e2e4 d7d5 e4d5 c7c6 d5c6 g7g6 c6b7 a7a6 b7c8n b8d7 d2d3 e7e6 a2a3 a6a5"),
    ("Not-3", "", "e2e4 e7e5 d2d3 d7d6 a2a3 a7a6 c2c3 c7c6 b2b3 b7b6 g2g3 g7g6"),
    ("Not-4", "", "e2e4 d7d5 e4d5 c7c6 d5c6 g7g6 c6b7 a7a6 b7c8n b8d7 d2d3 e7e6 a2a3 a6a5 c2c3 f8g7 b2b3 a8c8"),
    ("Not-5", "", "e2e4 d7d5 e4d5 c7c6 d5c6 g7g6 c6b7 a7a6 b7c8q d8c8 d2d3 e7e6 a2a3 a6a5"),
    ("Length-1", "", "e2e4 e7e5 d2d3 d7d6 a2a3 a7a6 c2c3 c7c6 b2b3 b7b6 g2g3 h7h6 g1f3 g7g6 h2h3 a6a5"),
    ("Length-2", "", "e2e4 e7e5 d2d3 d7d6 a2a3 a7a6 c2c3 c7c6 b2b3 b7b6 g2g3 h7h6 h2h3 g7g6 g1f3 a6a5"),
    ("Length-3", "", "e2e4 e7e5 d2d3 d7d6 a2a3 a7a6 c2c3 c7c6 b2b3 b7b6 g2g3 h7h6 h2h3 g7g6 a3a4 a6a5 g1f3 f8g7"),
    ("Length-4", "", "e2e4 e7e5 d2d3 d7d6 a2a3 a7a6 c2c3 h7h6 g1f3 b7b6 g2g3 g7g6"),
    (
        "Length-5",
        "",
        "e2e4 e7e5 d2d3 d7d6 a2a3 a7a6 c2c3 c7c6 b2b3 b7b6 g2g3 g7g6 h2h3 f8g7 a3a4 a6a5 f1g2 c8b7 c1e3 h7h6 g1f3 b8d7",
    ),
    ("Length-6", "", "e2e4 e7e5 d2d3 d7d6 a2a3 a7a6 c2c3 c7c6 b2b3 b7b6 g1f3 h7h6 g2g3 g7g6"),
    ("Length-7", "", "e2e4 e7e5 d2d3 d7d6 a2a3 h7h6 g1f3 a7a6 b2b3 b7b6 g2g3 g7g6"),
    ("Castling-1", "", "e2e4 e7e5 g1f3 d7d6 f1e2 a7a6 O-O b7b6 d2d3 g7g6"),
    ("Castling-2", "", "e2e4 e7e5 d2d3 g8f6 a2a3 f8e7 b2b3 O-O g2g3 d7d6"),
    ("Castling-3", "", "d2d4 d7d5 b1c3 a7a6 c1f4 b7b6 d1d2 g7g6 O-O-O e7e6"),
    // The main line plays 4.d3, the variation castles.
    ("Castling-4", "", "e2e4 e7e5 g1f3 d7d6 f1e2 a7a6 ( d2d3 b7b6 a2a3 g7g6 ) O-O b7b6"),
    ("Boxes-1", "8/8/1k6/8/8/8/6K1/5Q1R w - - 0 1", "f1f7 b6c5 h1h5 c5d4 g2g3 d4c3"),
    ("Boxes-2", "k7/7p/8/8/8/8/6K1/3R1Q2 w - - 0 1", "f1f7 h7h6 d1d8"),
    ("Boxes-3", "", "e2e4 e7e5 d1h5 b8c6 h5f7 e8f7 d2d3 d7d6 a2a3 a7a6"),
    ("Boxes-4", "", "e2e4 e7e5 f1c4 b8c6 d1h5 g8f6 h5f7"),
    ("Boxes-5", "k7/7p/1K6/8/8/8/8/3R4 w - - 0 1", "d1d2 h7h6 d2d8"),
    ("Boxes-6", "8/8/1k6/8/8/8/6K1/5Q1R w - - 0 1", "h1h6 b6c5 f1f7 c5d4 g2g3 d4c3"),
    ("Double", "4k3/8/8/8/4N3/8/4R3/4K3 w - - 0 1", "e4f6 e8f7"),
    ("Stalemate", "k7/8/2K5/8/8/8/8/1Q6 w - - 0 1", "b1b6"),
];

fn classic_record(fen: &str, line: &str) -> Vec<u8> {
    let mut toks: Vec<Tok<'_>> = line
        .split_whitespace()
        .map(|t| match t {
            "(" => Tok::Var,
            ")" => Tok::End,
            m => Tok::Mv(m),
        })
        .collect();
    toks.push(Tok::End);
    if fen.is_empty() {
        return classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &toks, 0, false));
    }
    let board = gigachess::fen::parse_fen(fen).expect("a board");
    let names: Vec<(String, Role, Color)> = (0..64u8)
        .filter_map(|i| {
            let p = board.piece_at(Square::new(i))?;
            Some((String::from_utf8_lossy(&Square::new(i).to_alg()).into_owned(), p.role, p.color))
        })
        .collect();
    let pieces: Vec<(&str, Role, Color)> = names.iter().map(|(s, r, c)| (s.as_str(), *r, *c)).collect();
    let start = classic::start_position(&pieces, false, 0, 0);
    classic::move_record(0x40, Some(&start), None, &classic::encode(&board, &toks, 0, false))
}

fn classic_db<'a>(name: &str, games: impl IntoIterator<Item = (&'a str, &'a str)>) -> TempDb {
    let mut b = Builder::new();
    for (fen, line) in games {
        b.game(&classic_record(fen, line));
    }
    b.write(name)
}

fn twocbh_db<'a>(name: &str, games: impl IntoIterator<Item = &'a str>) -> TempDb {
    let temp = TempDb::create(name);
    let mut b = twocbh::Builder::new();
    b.player("White", "A");
    b.player("Black", "B");
    b.tournament_with_type("Nowhere", "", 0, 0);
    for line in games {
        let (mut board, mut stack, mut words) = (Board::startpos(), Vec::new(), Vec::new());
        let mut branch = false;
        for t in line.split_whitespace() {
            match t {
                "(" => {
                    stack.push(board);
                    branch = true;
                }
                ")" => {
                    board = stack.pop().expect("an open alternative");
                    words.push(0xffff);
                }
                m => {
                    let back = if board.turn() == Color::White { '1' } else { '8' };
                    let m = match m {
                        "O-O" => format!("e{back}g{back}"),
                        "O-O-O" => format!("e{back}c{back}"),
                        m => m.to_owned(),
                    };
                    words.extend(twocbh::words(&mut board, &m));
                    // 2CBH marks the alternatives after the move they replace.
                    if std::mem::take(&mut branch) {
                        words.push(0xfffd);
                    }
                }
            }
        }
        words.push(0xffff);
        let at = b.moves(1, &words);
        let rec = b.game(at);
        twocbh::set_entities(rec, 0, 1, 0);
        rec[0x30..0x40].copy_from_slice(&[0xff; 16]);
    }
    b.write_to(&temp);
    temp
}

fn ids(session: &NativeQuerySession<'_>, m: &Manoeuvre) -> Vec<u32> {
    let run = |threads| {
        session
            .search_manoeuvre(
                &q::Query::new(q::Expr::True),
                m,
                &SearchContext::new(threads).unwrap(),
                1,
                0,
                None,
                q::Cancellation::default(),
            )
            .expect("a search")
            .0
    };
    let one = run(1);
    assert_eq!(one, run(4), "the thread count does not change the answer");
    one
}

type Set = fn(&mut Manoeuvre);

/// What ChessBase found, or its documented meaning where a line says so.
const MEASURED: [(&str, Set, &[&str]); 17] = [
    ("wP????=N; ~b?????xN", |_| (), &["Not-2", "Not-4"]),
    ("bPh7h6; wNg1f3", |m| (m.first, m.last, m.length) = (5, 10, 3), &["Length-1", "Length-2", "Length-4"]),
    ("bPh7h6; wNg1f3", |m| (m.first, m.last, m.length) = (8, 10, 3), &[]),
    ("bPh7h6; wNg1f3", |m| (m.first, m.last, m.length) = (4, 7, 3), &["Length-1", "Length-4", "Length-7"]),
    (
        "bPh7h6",
        |m| (m.first, m.last) = (4, 10),
        &["Length-1", "Length-2", "Length-3", "Length-4", "Length-6", "Length-7"],
    ),
    ("wPg2g3; wPh2h3", |m| m.length = 3, &["Length-2", "Length-3", "Length-5"]),
    ("wKe1g1", |m| m.mirror = true, &["Castling-1", "Castling-2"]),
    ("wQ??f7; w?????#", |m| m.ordered = false, &["Boxes-2"]),
    ("wQ??f7; w?????+", |m| m.ordered = false, &["Boxes-1", "Boxes-2", "Boxes-6"]),
    // Not measured: from the boxes' names and the official help.
    ("wKe1g1", |_| (), &["Castling-1"]),
    ("wKe1g1", |m| m.include_variations = true, &["Castling-1", "Castling-4"]),
    ("wKe1c1", |_| (), &["Castling-3"]),
    ("wQ??f7; w?????+", |_| (), &["Boxes-1", "Boxes-2"]),
    ("wQ??f7xP; bK??f7xQ", |_| (), &["Boxes-3"]),
    ("w?????++", |_| (), &["Double"]),
    ("w?????$", |_| (), &["Stalemate"]),
    ("w?????#", |_| (), &["Boxes-2", "Boxes-4", "Boxes-5"]),
];

#[test]
fn measured_memberships_hold_in_both_formats() {
    let classic = classic_db("query_manoeuvre_classic", GAMES.iter().map(|g| (g.1, g.2)));
    // The 2CBH fixture has no set-up positions.
    let usual = || GAMES.iter().filter(|g| g.1.is_empty());
    let native = twocbh_db("query_manoeuvre_twocbh", usual().map(|g| g.2));
    for (temp, names) in
        [(&classic, GAMES.iter().map(|g| g.0).collect::<Vec<_>>()), (&native, usual().map(|g| g.0).collect::<Vec<_>>())]
    {
        let db = Database::open(temp.base()).expect("open");
        let session = NativeQuerySession::new(&db).expect("a session");
        for (text, set, expected) in MEASURED {
            let mut m = Manoeuvre::new(parse_manoeuvre(text).expect("steps"));
            set(&mut m);
            let found: Vec<&str> = ids(&session, &m).iter().map(|&id| names[id as usize - 1]).collect();
            let expected: Vec<&str> = expected.iter().copied().filter(|n| names.contains(n)).collect();
            assert_eq!(found, expected, "{m:?}");
        }
    }
}

#[test]
fn a_manoeuvre_combines_with_the_query_the_range_and_the_limit() {
    let temp = classic_db("query_manoeuvre_combined", [("", "e2e4 e7e5"), ("", "d2d4"), ("", "e2e4"), ("", "")]);
    let db = Database::open(temp.base()).expect("open");
    let session = NativeQuerySession::new(&db).expect("a session");
    let context = SearchContext::new(2).unwrap();
    let e4 = Manoeuvre::new(parse_manoeuvre("wPe2e4").unwrap());
    let run = |query: &q::Query, first, last, retain| {
        session.search_manoeuvre(query, &e4, &context, first, last, retain, q::Cancellation::default())
    };
    let every = q::Query::new(q::Expr::True);
    let (found, total) = run(&every, 1, 0, Some(1)).expect("a search");
    assert_eq!((found, total.matches, total.replayed_records), (vec![1], 2, 4), "the count covers the whole range");
    assert!(!total.header_only, "manoeuvre replay is not header-only");
    let (found, zero) = run(&every, 1, 0, Some(0)).unwrap();
    assert!(found.is_empty());
    assert_eq!(zero.matches, 2);
    assert_eq!(zero.replayed_records, 4);
    assert!(!zero.header_only);
    assert_eq!(run(&every, 2, 3, None).expect("a search").0, [3]);
    let short = q::Query::new(q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Score(q::Score::WhiteWin))));
    let kept = session.search_range_u32(&short, &context, 1, 0, None, q::Cancellation::default()).unwrap().0;
    let both = run(&short, 1, 0, None).expect("a search");
    assert_eq!(both.1.replayed_records, kept.len() as u64, "only records the query keeps are replayed");
    assert!(both.0.iter().all(|id| kept.contains(id)));

    let texts = every.clone().with_eligibility(q::Eligibility::GuidingTexts);
    assert!(matches!(run(&texts, 1, 0, None), Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))));
    let stop = || true;
    assert!(
        session.search_manoeuvre(&every, &e4, &context, 1, 0, None, q::Cancellation(Some(&stop))).is_err(),
        "a cancelled search has no answer"
    );
}

/// A small deterministic generator, so a failure can be repeated.
struct Random(u64);
impl Random {
    fn below(&mut self, bound: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % bound as u64) as usize
    }
    fn mv(&mut self, board: &Board) -> Option<Move> {
        let moves = board.legal_moves();
        // Captures, checks and promotions are rare in random play: prefer them.
        let loud: Vec<Move> = moves
            .iter()
            .copied()
            .filter(|&m| {
                let mut b = *board;
                b.play(m).unwrap();
                b.checkers_bb() != 0
                    || m.promotion().is_some()
                    || board.piece_at(m.to()).is_some_and(|p| p.color != board.turn())
            })
            .collect();
        match (moves.len(), loud.len()) {
            (0, _) => None,
            (_, l) if l > 0 && self.below(2) == 0 => Some(loud[self.below(l)]),
            (n, _) => Some(moves[self.below(n)]),
        }
    }
}

/// One move with everything the verifier needs, read off the two boards.
#[derive(Clone)]
struct Played {
    side: Color,
    piece: Role,
    from: String,
    to: String,
    captured: Option<Role>,
    promoted: Option<Role>,
    checkers: u32,
    stuck: bool,
    number: u32,
    /// The square a man was taken on.
    taken_on: Option<Square>,
    themes: Themes,
}

fn played(before: &Board, mv: Move, previous: Option<&Played>) -> (String, Played, Board) {
    let mut after = *before;
    after.play(mv).expect("a legal move");
    let side = before.turn();
    let piece = before.piece_at(mv.from()).expect("a mover").role;
    let castles = before.piece_at(mv.to()).is_some_and(|p| p.color == side);
    let kingside = mv.to().file() > mv.from().file();
    let name = |s: Square| String::from_utf8_lossy(&s.to_alg()).into_owned();
    let to = if castles { Square::from_coords(if kingside { 6 } else { 2 }, mv.from().rank()) } else { mv.to() };
    // Whatever the other side lost is what was captured, en passant included.
    let count = |b: &Board, r: Role| {
        (0..64).filter(|&i| b.piece_at(Square::new(i)).is_some_and(|p| p.color != side && p.role == r)).count()
    };
    let captured = [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen]
        .into_iter()
        .find(|&r| count(before, r) != count(&after, r));
    let token = match (castles, kingside) {
        (true, true) => "O-O".to_owned(),
        (true, false) => "O-O-O".to_owned(),
        _ => {
            let promotion = mv.promotion().map_or(String::new(), |r| r.char_upper().to_ascii_lowercase().to_string());
            format!("{}{}{promotion}", name(mv.from()), name(mv.to()))
        }
    };
    let fact = Played {
        side,
        piece,
        from: name(mv.from()),
        to: name(to),
        captured,
        promoted: mv.promotion(),
        checkers: after.checkers_bb().count_ones(),
        stuck: after.legal_moves().is_empty(),
        number: u32::from(after.fullmove_number()),
        taken_on: captured.map(|_| mv.to()),
        themes: move_themes(
            before,
            mv,
            previous.and_then(|p| p.taken_on),
            Themes::ALL.iter().fold(Themes::NONE, |all, &(theme, _)| all.union(theme)),
        ),
    };
    (token, fact, after)
}

/// Writes a random tree to `text`, and every line of it, from the first move
/// and without the moves it replaces, to `lines` (the main line first).
fn tree(
    r: &mut Random,
    board: &Board,
    left: usize,
    nested: usize,
    line: &[Played],
    text: &mut Vec<String>,
    lines: &mut Vec<Vec<Played>>,
) {
    let (mut board, mut line) = (*board, line.to_vec());
    for left in (0..left).rev() {
        let Some(mv) = r.mv(&board) else { break };
        let other = if nested < 3 && r.below(8) == 0 { r.mv(&board).filter(|&o| o != mv) } else { None };
        let (token, fact, after) = played(&board, mv, line.last());
        let mut main = line.clone();
        main.push(fact);
        let Some(other) = other else {
            text.push(token);
            (board, line) = (after, main);
            continue;
        };
        text.extend(["(".to_owned(), token]);
        tree(r, &after, left, nested + 1, &main, text, lines);
        text.push(")".to_owned());
        let (token, fact, after) = played(&board, other, line.last());
        line.push(fact);
        text.push(token);
        let left = r.below(8);
        return tree(r, &after, left, nested + 1, &line, text, lines);
    }
    lines.push(line);
}

/// A step as its notation, read character by character.
fn step_holds(step: &str, m: &Played) -> bool {
    let c: Vec<char> = step.trim_start_matches('~').chars().collect();
    let joker = |p: char, v: char| p == '?' || p == '-' || p == v;
    let squares: Vec<char> = m.from.chars().chain(m.to.chars()).collect();
    let mut rest = &c[6..];
    // Of the themes one is enough, a sacrifice is asked for by itself.
    let (mut themes, mut shown) = (0, 0);
    let mut ok = (c[0] == 'a' || c[0] == if m.side == Color::White { 'w' } else { 'b' })
        && joker(c[1], m.piece.char_upper())
        && (0..4).all(|i| joker(c[2 + i], squares[i]));
    while let [mark, tail @ ..] = rest {
        rest = tail;
        ok &= match mark {
            'x' | '=' => {
                let (wanted, got) = (tail[0], if *mark == 'x' { m.captured } else { m.promoted });
                rest = &tail[1..];
                if wanted == '0' { got.is_none() } else { got.is_some_and(|r| joker(wanted, r.char_upper())) }
            }
            '+' if tail.first() == Some(&'+') => {
                rest = &tail[1..];
                m.checkers > 1
            }
            '+' => m.checkers > 0,
            '#' => m.checkers > 0 && m.stuck,
            '$' => m.checkers == 0 && m.stuck,
            '!' => m.themes.contains(Themes::SACRIFICE),
            letter => {
                rest = &tail[2..];
                let letters: String = [*letter, tail[0], tail[1]].into_iter().collect();
                let theme = Themes::ALL.iter().find(|(_, name)| *name == letters).expect("a theme").0;
                (themes, shown) = (themes + 1, shown + u32::from(m.themes.contains(theme)));
                true
            }
        };
    }
    ok && (themes == 0 || shown > 0)
}

/// The step for the other side: colours and ranks exchanged, as text.
fn exchanged(step: &str) -> String {
    let mut c: Vec<char> = step.chars().collect();
    let at = usize::from(c[0] == '~');
    c[at] = match c[at] {
        'w' => 'b',
        'b' => 'w',
        other => other,
    };
    for i in [at + 3, at + 5] {
        if let Some(d) = c[i].to_digit(10) {
            c[i] = char::from_digit(9 - d, 10).unwrap();
        }
    }
    c.into_iter().collect()
}

/// Tries every choice of moves for the steps.
fn occurs(line: &[Played], steps: &[String], m: &Manoeuvre) -> bool {
    fn choose(line: &[Played], steps: &[String], m: &Manoeuvre, chosen: &mut Vec<usize>) -> bool {
        let Some(step) = steps.get(chosen.len()) else {
            return chosen.iter().max().unwrap() - chosen.iter().min().unwrap() <= m.length as usize;
        };
        if step.starts_with('~') {
            let from = chosen[0] + 1;
            return !line.iter().skip(from).take(m.length as usize).any(|p| step_holds(step, p));
        }
        (0..line.len()).any(|i| {
            if chosen.contains(&i)
                || (m.ordered && chosen.last().is_some_and(|&l| l > i))
                || !(m.first..=m.last).contains(&line[i].number)
                || !step_holds(step, &line[i])
            {
                return false;
            }
            chosen.push(i);
            let found = choose(line, steps, m, chosen);
            chosen.pop();
            found
        })
    }
    choose(line, steps, m, &mut Vec::new())
}

/// A step that some move of the game nearly or fully satisfies.
fn random_step(r: &mut Random, line: &[Played]) -> String {
    let m = &line[r.below(line.len())];
    let mut keep = |c: char, odds: usize| if r.below(odds) == 0 { c } else { '?' };
    let side = if m.side == Color::White { 'w' } else { 'b' };
    let squares: Vec<char> = m.from.chars().chain(m.to.chars()).collect();
    let mut step: String = [if keep(side, 1) == '?' || r_even(m) { 'a' } else { side }, keep(m.piece.char_upper(), 2)]
        .into_iter()
        .chain(squares.into_iter().map(|c| keep(c, 3)))
        .collect();
    match (m.captured, keep('y', 2)) {
        (Some(role), 'y') => step.extend(['x', keep(role.char_upper(), 2)]),
        (None, 'y') if keep('y', 3) == 'y' => step.push_str("x0"),
        _ => {}
    }
    if let (Some(role), 'y') = (m.promoted, keep('y', 2)) {
        step.extend(['=', keep(role.char_upper(), 2)]);
    }
    if keep('y', 2) == 'y' {
        step.push_str(match (m.checkers, m.stuck) {
            (0, true) => "$",
            (0, false) => "",
            (_, true) => "#",
            (1, _) => "+",
            _ => "++",
        });
    }
    // Up to two of the letters, half the time those of the move itself.
    for _ in 0..r.below(3) {
        let (theme, letters) = Themes::ALL[r.below(Themes::ALL.len())];
        if !step.contains(letters) && (m.themes.contains(theme) || r.below(2) == 0) {
            step.push_str(letters);
        }
    }
    step
}

fn r_even(m: &Played) -> bool {
    m.number.is_multiple_of(3)
}

#[test]
fn random_trees_agree_with_the_slow_verifier() {
    let mut r = Random(0x2545_f491_4f6c_dd1d);
    let mut texts = Vec::new();
    let mut games = Vec::new();
    for _ in 0..60 {
        let (mut text, mut lines) = (Vec::new(), Vec::new());
        let plies = 1 + r.below(90);
        tree(&mut r, &Board::startpos(), plies, 0, &[], &mut text, &mut lines);
        texts.push(text.join(" "));
        games.push(lines);
    }
    assert!(games.iter().filter(|lines| lines.len() > 1).count() > 20, "most games branch");
    let classic = classic_db("query_manoeuvre_random_classic", texts.iter().map(|t| ("", t.as_str())));
    let native = twocbh_db("query_manoeuvre_random_twocbh", texts.iter().map(String::as_str));
    let dbs = [&classic, &native].map(|t| Database::open(t.base()).expect("open"));
    let sessions = dbs.each_ref().map(|db| NativeQuerySession::new(db).expect("a session"));

    let (mut some, mut only_in_variations, mut absent) = (0, 0, 0);
    for round in 0..200 {
        let game = &games[r.below(games.len())];
        let line = &game[r.below(game.len())];
        let count = 1 + r.below(4);
        let mut steps: Vec<String> = (0..count).map(|_| random_step(&mut r, line)).collect();
        let mut m = Manoeuvre::new(Vec::new());
        if round % 5 == 0 {
            steps.truncate(1);
            steps.push(format!("~{}", random_step(&mut r, line)));
            absent += 1;
        } else {
            m.ordered = r.below(2) == 0;
            m.first = r.below(12) as u32;
            m.last = m.first + r.below(40) as u32;
        }
        m.length = (steps.len() as u32 - 1).max(1) + r.below(12) as u32;
        m.mirror = r.below(3) == 0;
        m.steps = parse_manoeuvre(&steps.join("; ")).expect("valid steps");
        let mut tracks = vec![steps.clone()];
        if m.mirror {
            tracks.push(steps.iter().map(|s| exchanged(s)).collect());
        }
        let mut found = [Vec::new(), Vec::new()];
        for (i, lines) in games.iter().enumerate() {
            let hit = |line: &Vec<Played>| tracks.iter().any(|t| occurs(line, t, &m));
            if hit(&lines[0]) {
                found[0].push(i as u32 + 1);
            }
            if lines.iter().any(hit) {
                found[1].push(i as u32 + 1);
            }
        }
        some += usize::from(!found[0].is_empty());
        only_in_variations += usize::from(found[0] != found[1]);
        for (variations, expected) in [(false, &found[0]), (true, &found[1])] {
            m.include_variations = variations;
            for session in &sessions {
                assert_eq!(&ids(session, &m), expected, "{steps:?} {m:?}");
            }
        }
    }
    assert!(some > 60 && only_in_variations > 15 && absent == 40, "{some} {only_in_variations} {absent}");
}

#[test]
fn manoeuvre_bounded_waves_preserve_order_count_and_late_failure() {
    const WAVE: u32 = 65_536;
    const ALL_WAVE: u32 = 262_144;
    let hit = classic_record("", "e2e4");
    let miss = classic_record("", "d2d4");
    let bad = vec![0, 0xff, 0xff, 0xff];
    let expected = [1, WAVE, WAVE + 1, ALL_WAVE, ALL_WAVE + 1, ALL_WAVE + 2];
    let make = |name: &str, corrupt: bool| {
        let mut b = Builder::new();
        for id in 1..=ALL_WAVE + 2 {
            b.game(if corrupt && id == ALL_WAVE + 2 {
                &bad
            } else if expected.contains(&id) {
                &hit
            } else {
                &miss
            });
        }
        b.write(name)
    };
    let fixture = make("manoeuvre-wave", false);
    let db = Database::open(fixture.base()).unwrap();
    let s = NativeQuerySession::new(&db).unwrap();
    let q = q::Query::new(q::Expr::True);
    let m = Manoeuvre::new(parse_manoeuvre("wPe2e4").unwrap());
    for (workers, retain) in [(1, None), (4, Some(0)), (4, Some(1)), (4, Some(3)), (4, None)] {
        let c = SearchContext::new(workers).unwrap();
        let (ids, stats) = s.search_manoeuvre(&q, &m, &c, 1, 0, retain, q::Cancellation::default()).unwrap();
        assert_eq!(ids, expected[..retain.unwrap_or(expected.len()).min(expected.len())]);
        assert_eq!(stats.matches, expected.len() as u64);
        assert_eq!(stats.replayed_records, u64::from(ALL_WAVE + 2));
        assert!(!stats.header_only);
    }
    let c = SearchContext::new(4).unwrap();
    let visits = std::sync::atomic::AtomicUsize::new(0);
    let stop = || visits.fetch_add(1, std::sync::atomic::Ordering::Relaxed) > 100_000;
    assert!(s.search_manoeuvre(&q, &m, &c, 1, 0, Some(0), q::Cancellation(Some(&stop))).is_err());
    let damaged = make("manoeuvre-wave-corrupt", true);
    let db = Database::open(damaged.base()).unwrap();
    let s = NativeQuerySession::new(&db).unwrap();
    assert!(
        s.search_manoeuvre(&q, &m, &c, 1, 0, Some(0), q::Cancellation::default()).is_err(),
        "retain zero must still report a late invalid record"
    );
    assert!(
        s.search_manoeuvre(&q, &m, &c, 1, 0, None, q::Cancellation::default()).is_err(),
        "unbounded output must still report a late invalid record"
    );
}
