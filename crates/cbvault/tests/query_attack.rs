//! The "Attacks" search over generated classic and 2CBH databases: which
//! positions of a game are read, and random game trees against a slow verifier
//! that walks the board square by square.

use cbvault::bridge::{Database, SearchContext};
use cbvault::query::{
    AttackForce, Attacks, Manoeuvre, NativeQueryError, NativeQuerySession, aimed_at, contracts as q, parse_manoeuvre,
};
use cbvault_fixtures::classic::{self, Builder, Tok};
use cbvault_fixtures::{TempDb, twocbh};
use gigachess::{Board, Color, Move, Role, Square};

/// A tree is written as moves; `(` opens an alternative to the next move, `)` ends
/// a line.
fn classic_db<'a>(name: &str, games: impl IntoIterator<Item = &'a str>) -> TempDb {
    let mut b = Builder::new();
    for line in games {
        let mut toks: Vec<Tok<'_>> = line
            .split_whitespace()
            .map(|t| match t {
                "(" => Tok::Var,
                ")" => Tok::End,
                m => Tok::Mv(m),
            })
            .collect();
        toks.push(Tok::End);
        b.game(&classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &toks, 0, false)));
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

/// The page written as `target attackers/defenders [=]`.
fn page(text: &str) -> Attacks {
    let mut parts = text.split_whitespace();
    let mut page = Attacks::parse_target(parts.next().unwrap()).unwrap();
    let (by, defended) = parts.next().unwrap().split_once('/').unwrap();
    let force = |t: &str| if t.is_empty() { AttackForce::default() } else { AttackForce::parse(t).unwrap() };
    (page.attacked_by, page.defended_by) = (force(by), force(defended));
    page.exact = parts.next() == Some("=");
    page
}

fn ids(session: &NativeQuerySession<'_>, page: &Attacks) -> Vec<u32> {
    // Shared by every search: starting threads would cost more than the searches.
    static CONTEXTS: std::sync::LazyLock<[SearchContext; 2]> =
        std::sync::LazyLock::new(|| [1, 4].map(|threads| SearchContext::new(threads).unwrap()));
    let every = q::Query::new(q::Expr::True);
    let [one, four] = CONTEXTS.each_ref().map(|context| {
        session.search_attacks(&every, page, None, context, 1, 0, None, q::Cancellation::default()).expect("a search").0
    });
    assert_eq!(one, four, "the thread count does not change the answer");
    one
}

#[test]
fn every_position_of_the_searched_lines_counts() {
    let games = [
        // No move at all: only the starting position, where Nb1 is defended by Ra1.
        "",
        // The last position, right after a capture: Ne5 attacks d7.
        "e2e4 e7e5 g1f3 g8f6 f3e5",
        // The main line plays 3.a3, the variation 3.Bb5, which attacks Nc6.
        "e2e4 e7e5 g1f3 b8c6 ( a2a3 a7a6 ) f1b5",
        // Bb5 for one ply only.
        "e2e4 e7e5 g1f3 b8c6 f1b5 c6d4",
    ];
    let dbs = [classic_db("query_attack_classic", games), twocbh_db("query_attack_twocbh", games)];
    for temp in &dbs {
        let db = Database::open(temp.base()).expect("open");
        let session = NativeQuerySession::new(&db).expect("a session");
        let run = |text: &str, variations| {
            let mut page = page(text);
            page.include_variations = variations;
            ids(&session, &page)
        };
        assert_eq!(run("wNb1 /R =", false), [1, 2, 3, 4], "the starting position counts");
        assert_eq!(run("bPd7 N/", false), [2], "the last position counts, after a capture too");
        assert_eq!(run("bNc6 B/", false), [4], "one ply is enough");
        assert_eq!(run("bNc6 B/", true), [3, 4]);
        assert_eq!(run("bNc6 B/PP =", true), [3, 4], "b7 and d7");
        assert_eq!(run("bNc6 B/P =", true), [0u32; 0]);
    }
}

#[test]
fn attacks_combine_with_the_query_a_manoeuvre_the_range_and_the_limit() {
    let temp = classic_db("query_attack_combined", ["e2e4 d7d5", "d2d4 d7d5", "e2e4 d7d5 a2a3", "", "e2e4 d7d5"]);
    let db = Database::open(temp.base()).expect("open");
    let session = NativeQuerySession::new(&db).expect("a session");
    let context = SearchContext::new(2).unwrap();
    let hit = page("bP P/");
    let run = |query: &q::Query, page: &Attacks, m: Option<&Manoeuvre>, first, last, retain| {
        session.search_attacks(query, page, m, &context, first, last, retain, q::Cancellation::default())
    };
    let every = q::Query::new(q::Expr::True);
    let (found, total) = run(&every, &hit, None, 1, 0, Some(1)).expect("a search");
    assert_eq!((found, total.matches, total.replayed_records), (vec![1], 3, 5), "the count covers the whole range");
    assert!(!total.header_only, "the page is not header-only");
    assert_eq!(run(&every, &hit, None, 2, 4, None).unwrap().0, [3]);
    assert_eq!(run(&every, &hit, None, 9, 0, None).unwrap().0, [0u32; 0]);

    let a3 = Manoeuvre::new(parse_manoeuvre("wPa2a3").unwrap());
    let (found, total) = run(&every, &hit, Some(&a3), 1, 0, None).expect("a search");
    assert_eq!((found, total.matches), (vec![3], 1));
    let d4 = Manoeuvre::new(parse_manoeuvre("wPd2d4").unwrap());
    assert!(run(&every, &hit, Some(&d4), 1, 0, None).unwrap().0.is_empty(), "both pages must hold");

    let texts = every.clone().with_eligibility(q::Eligibility::GuidingTexts);
    assert!(matches!(
        run(&texts, &hit, None, 1, 0, None),
        Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))
    ));
    for bad in ["bN /", "bN / =", "bK P/"] {
        let refused = run(&every, &page(bad), None, 1, 0, None);
        assert!(matches!(refused, Err(NativeQueryError::Contract(q::QueryError::Invalid(_)))), "{bad}");
    }
    // Typed callers can bypass the CLI parser, but not query admission.
    let mut oversized = hit;
    oversized.attacked_by = AttackForce { men: [255; 6], additional: 255 };
    assert!(matches!(
        run(&every, &oversized, None, 9, 0, Some(0)),
        Err(NativeQueryError::Contract(q::QueryError::Invalid(_)))
    ));
    let stop = || true;
    assert!(
        session.search_attacks(&every, &hit, None, &context, 1, 0, None, q::Cancellation(Some(&stop))).is_err(),
        "a cancelled search has no answer"
    );
}

#[test]
fn starting_witness_can_stop_but_an_unresolved_record_must_report_corruption() {
    use cbvault_chess::movetable::{Color as MColor, Piece as MPiece};
    let temp = TempDb::create("query_attack_corrupt_first");
    let mut b = twocbh::Builder::new();
    b.player("White", "A");
    b.player("Black", "B");
    b.tournament_with_type("Nowhere", "", 0, 0);
    let bad = twocbh::quiet(MColor::White, MPiece::Queen, "d1", "d8");
    let offset = b.moves(1, &[bad, 0xffff]);
    let rec = b.game(offset);
    twocbh::set_entities(rec, 0, 1, 0);
    rec[0x30..0x40].copy_from_slice(&[0xff; 16]);
    b.write_to(&temp);
    let db = Database::open(temp.base()).unwrap();
    let session = NativeQuerySession::new(&db).unwrap();
    let context = SearchContext::new(1).unwrap();
    let every = q::Query::new(q::Expr::True);
    let run =
        |p: &Attacks| session.search_attacks(&every, p, None, &context, 1, 0, Some(0), q::Cancellation::default());
    let (retained, stats) = run(&page("wNb1 /R")).unwrap();
    assert!(retained.is_empty());
    assert_eq!(stats.matches, 1, "initial position proves existence even without retained IDs");
    assert!(matches!(run(&page("bNc6 B/")), Err(NativeQueryError::Database(_))));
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
        (!moves.is_empty()).then(|| moves[self.below(moves.len())])
    }
}

/// How often each kind of each side aims at a square, `[color][role]`, found by
/// walking away from the square in every direction.
fn walked(board: &Board, target: Square) -> [[u8; 6]; 2] {
    let at = |file: i32, rank: i32| {
        let inside = (0..8).contains(&file) && (0..8).contains(&rank);
        inside.then(|| board.piece_at(Square::from_coords(file as u8, rank as u8)))
    };
    let (file, rank) = (i32::from(target.file()), i32::from(target.rank()));
    let mut seen = [[0; 6]; 2];
    for (df, dr) in [(1, 2), (2, 1), (2, -1), (1, -2), (-1, -2), (-2, -1), (-2, 1), (-1, 2)] {
        if let Some(Some(p)) = at(file + df, rank + dr)
            && p.role == Role::Knight
        {
            seen[p.color.index()][p.role.index()] += 1;
        }
    }
    for (df, dr) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
        for step in 1.. {
            let Some(here) = at(file + df * step, rank + dr * step) else { break };
            let Some(p) = here else { continue };
            let diagonal = df != 0 && dr != 0;
            let aims = match p.role {
                Role::Queen => true,
                Role::Rook => !diagonal,
                Role::Bishop => diagonal,
                Role::King => step == 1,
                // A white pawn stands below what it attacks.
                Role::Pawn => diagonal && step == 1 && (dr < 0) == (p.color == Color::White),
                Role::Knight => false,
            };
            if !aims {
                break;
            }
            seen[p.color.index()][p.role.index()] += 1;
            if p.role == Role::King {
                break;
            }
        }
    }
    seen
}

/// Each man of a position, but the kings, with what [`walked`] finds around it.
type Men = Vec<(Square, Color, Role, [[u8; 6]; 2])>;

fn men(board: &Board) -> Men {
    let on = |square| board.piece_at(square).filter(|p| p.role != Role::King).map(|p| (square, p));
    (0..64).map(Square::new).filter_map(on).map(|(s, p)| (s, p.color, p.role, walked(board, s))).collect()
}

fn verified(men: &Men, page: &Attacks) -> bool {
    let enough = |seen: &[u8; 6], force: &AttackForce| {
        let (seen_all, asked) = (seen.iter().sum::<u8>(), force.men.iter().sum::<u8>() + force.additional);
        seen.iter().zip(force.men).all(|(&s, n)| s >= n)
            && if page.exact { seen_all == asked } else { seen_all >= asked }
    };
    for (square, color, role, seen) in men {
        if (*color, *role) == (page.color, page.role)
            && page.square.is_none_or(|s| s == *square)
            && enough(&seen[color.other().index()], &page.attacked_by)
            && enough(&seen[color.index()], &page.defended_by)
        {
            return true;
        }
    }
    false
}

/// Writes a random tree to `text`, and the positions of its lines to `lines`: the
/// whole main line first, then each variation from the position it leaves.
fn tree(
    r: &mut Random,
    mut line: Vec<Board>,
    left: usize,
    nested: usize,
    text: &mut Vec<String>,
    lines: &mut Vec<Vec<Board>>,
) {
    let token = |board: &Board, m: Move| {
        let square = |s: Square| String::from_utf8(s.to_alg().to_vec()).unwrap();
        if board.piece_at(m.to()).is_some_and(|p| p.color == board.turn()) {
            return if m.to().file() > m.from().file() { "O-O" } else { "O-O-O" }.to_owned();
        }
        let promoted = m.promotion().map_or(String::new(), |p| ["", "n", "b", "r", "q", ""][p.index()].to_owned());
        format!("{}{}{promoted}", square(m.from()), square(m.to()))
    };
    let after = |line: &[Board], m| {
        let mut next = line.to_vec();
        let mut board = *line.last().unwrap();
        board.play(m).unwrap();
        next.push(board);
        next
    };
    for left in (0..left).rev() {
        let board = *line.last().unwrap();
        let Some(mv) = r.mv(&board) else { break };
        let other = if nested < 3 && r.below(8) == 0 { r.mv(&board).filter(|&o| o != mv) } else { None };
        let Some(other) = other else {
            text.push(token(&board, mv));
            line = after(&line, mv);
            continue;
        };
        text.extend(["(".to_owned(), token(&board, mv)]);
        tree(r, after(&line, mv), left, nested + 1, text, lines);
        text.extend([")".to_owned(), token(&board, other)]);
        let left = r.below(8);
        return tree(r, after(&line[line.len() - 1..], other), left, nested + 1, text, lines);
    }
    lines.push(line);
}

#[test]
fn random_trees_agree_with_the_slow_verifier() {
    let mut r = Random(0x2545_f491_4f6c_dd1d);
    let (mut texts, mut games) = (Vec::new(), Vec::new());
    for _ in 0..60 {
        let (mut text, mut lines) = (Vec::new(), Vec::new());
        let plies = 1 + r.below(90);
        tree(&mut r, vec![Board::startpos()], plies, 0, &mut text, &mut lines);
        texts.push(text.join(" "));
        games.push(lines);
    }
    assert!(games.iter().filter(|lines| lines.len() > 1).count() > 20, "most games branch");
    for board in games.iter().flatten().flatten().step_by(7) {
        for square in (0..64).map(Square::new) {
            let men = aimed_at(board, square);
            for (color, seen) in [Color::White, Color::Black].map(|c| (c, walked(board, square)[c.index()])) {
                let roles = [Role::Pawn, Role::Knight, Role::Bishop, Role::Rook, Role::Queen, Role::King];
                let counted = roles.map(|role| (men[color.index()] & board.piece_bb(color, role)).count_ones() as u8);
                assert_eq!(counted, seen, "{board:?} {square:?}");
            }
        }
    }
    // Each game: the men of every position, its main line first.
    let games: Vec<Vec<Vec<Men>>> =
        games.iter().map(|lines| lines.iter().map(|line| line.iter().map(men).collect()).collect()).collect();
    let classic = classic_db("query_attack_random_classic", texts.iter().map(String::as_str));
    let native = twocbh_db("query_attack_random_twocbh", texts.iter().map(String::as_str));
    let dbs = [&classic, &native].map(|t| Database::open(t.base()).expect("open"));
    let sessions = dbs.each_ref().map(|db| NativeQuerySession::new(db).expect("a session"));

    let (mut some, mut only_in_variations) = (0, 0);
    let force = |r: &mut Random, letters: &str, most: usize| {
        let n = r.below(most + 1);
        (0..n).map(|_| letters.as_bytes()[r.below(letters.len())] as char).collect::<String>()
    };
    for _ in 0..120 {
        let mut text = String::from(["w", "b"][r.below(2)]);
        text.push(b"QRBNP"[r.below(5)] as char);
        if r.below(4) == 0 {
            text.extend([(b'a' + r.below(8) as u8) as char, (b'1' + r.below(8) as u8) as char]);
        }
        let (by, defended) = (force(&mut r, "QRBNPK**", 3), force(&mut r, "QRBNPK**", 2));
        if by.is_empty() && defended.is_empty() {
            continue;
        }
        text.push_str(&format!(" {by}/{defended}{}", ["", " ="][r.below(2)]));
        let mut page = page(&text);
        let expect = |lines: &[Vec<Men>]| lines.iter().flatten().any(|b| verified(b, &page));
        let found = |all: bool| -> Vec<u32> {
            let kept = |g: &&(u32, &Vec<Vec<Men>>)| expect(if all { g.1 } else { &g.1[..1] });
            (1u32..).zip(&games).collect::<Vec<_>>().iter().filter(kept).map(|g| g.0).collect()
        };
        let expected = [found(false), found(true)];
        some += usize::from(!expected[0].is_empty());
        only_in_variations += usize::from(expected[0] != expected[1]);
        for (variations, expected) in [false, true].into_iter().zip(&expected) {
            page.include_variations = variations;
            for session in &sessions {
                assert_eq!(&ids(session, &page), expected, "{text} {variations}");
            }
        }
    }
    assert!(some > 40 && only_in_variations > 20, "{some} {only_in_variations}");
}
