//! Generated cross-format annotation membership and borrowed evidence.
use cbvault::bridge::{Database, ReadMode};
use cbvault::query::native_expression::{MetadataSession, NativeQueryError, contracts as q};
use cbvault_fixtures::{TempDb, classic, twocbh};
use gigachess::Board;
use q::annotation::{Attachment, Criterion, Demand, Kind, Placement, Predicate, Scope, Value};

fn classic_fixture(corrupt: bool) -> TempDb {
    let stream = classic::encode(&Board::startpos(), &[classic::Tok::Mv("e2e4"), classic::Tok::End], 0, false);
    let moves = classic::move_record(0, None, None, &stream);
    let mut b = classic::Builder::new();
    b.game(&moves);
    b.annotations(&classic::annotation_items(
        1,
        &[
            classic::text_item(-1, false, 42, "Café strategy"),
            classic::text_item(0, true, 42, "ab"),
            classic::text_item(0, false, 42, "cd"),
            classic::symbols_item(0, 3, 0, 0),
            classic::squares_item(0, &[(2, 1)]),
        ],
    ));
    b.game(&moves);
    b.annotations(&classic::annotation_items(
        2,
        &[classic::text_item(0, false, 42, "cafeteria"), classic::symbols_item(0, 5, 0, 0)],
    ));
    let h = b.game(&moves);
    if corrupt {
        h[5..9].copy_from_slice(&u32::MAX.to_be_bytes());
    }
    b.write(if corrupt { "shared-annotation-classic-error" } else { "shared-annotation-classic" })
}
fn native_fixture(corrupt: bool) -> TempDb {
    let temp = TempDb::create(if corrupt { "shared-annotation-2cbh-error" } else { "shared-annotation-2cbh" });
    let mut b = twocbh::Builder::new();
    let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    let ann = b.annotations(&twocbh::annotations(&[
        (-1, vec![twocbh::text_annotation(false, 0, "Café strategy")]),
        (
            0,
            vec![
                twocbh::text_annotation(true, 0, "ab"),
                twocbh::text_annotation(false, 0, "cd"),
                twocbh::symbols_annotation(3, 0, 0),
                twocbh::squares_annotation(&[(2, "a1")]),
            ],
        ),
    ]));
    b.annotated_game(moves, ann);
    let ann = b.annotations(&twocbh::annotations(&[(
        0,
        vec![twocbh::text_annotation(false, 0, "cafeteria"), twocbh::symbols_annotation(5, 0, 0)],
    )]));
    b.annotated_game(moves, ann);
    if corrupt {
        b.annotated_game(moves, 100_000_000);
    } else {
        b.game(moves);
    }
    b.write_to(&temp);
    temp
}
fn atom(scope: Scope, criterion: Criterion) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Annotation(Predicate { scope, criterion }))
}
fn text(s: &str) -> Criterion {
    Criterion::Text { value: s.into(), mode: cbvault::query::TextMatch::Contains }
}
#[test]
fn annotation_membership_and_borrowed_evidence_both_native_formats() {
    let classic = classic_fixture(false);
    let native = native_fixture(false);
    for path in [classic.base(), native.base()] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let s = MetadataSession::new(&db).unwrap();
            let c = q::Cancellation::default();
            let ids = |e| {
                s.page(&q::Query::new(e), &q::PageRequest::new(20).unwrap().with_total(), c)
                    .unwrap()
                    .ids
                    .into_iter()
                    .map(|id| id.0)
                    .collect::<Vec<_>>()
            };
            assert_eq!(ids(atom(Scope::Any, Criterion::Any)), vec![1, 2]);
            assert_eq!(ids(atom(Scope::Any, Criterion::Any).negate()), vec![3]);
            assert_eq!(ids(atom(Scope::Any, text("cafe"))), vec![1, 2]);
            assert_eq!(ids(atom(Scope::Any, Criterion::WholeWord("cafe".into()))), vec![1]);
            assert!(ids(atom(Scope::Any, text("abcd"))).is_empty());
            assert_eq!(ids(atom(Scope::Record, Criterion::Kind(Kind::Text))), vec![1]);
            assert_eq!(ids(atom(Scope::Any, Criterion::Kind(Kind::ColoredSquare))), vec![1]);
            assert_eq!(ids(atom(Scope::Any, Criterion::Symbol(3))), vec![1]);
            assert_eq!(ids(atom(Scope::Any, Criterion::Symbol(3)).negate()), vec![2, 3]);
            assert_eq!(ids(atom(Scope::Any, Criterion::Symbol(999)).negate()), vec![1, 2, 3]);
            assert!(matches!(
                s.page(&q::Query::new(atom(Scope::VariationMove, Criterion::Any)), &q::PageRequest::new(1).unwrap(), c),
                Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))
            ));
            let query = q::Query::new(atom(Scope::Any, Criterion::Any));
            let p = s.page(&query, &q::PageRequest::new(1).unwrap().with_total(), c).unwrap();
            assert_eq!(p.exact_total, Some(2));
            let wire = p.next.unwrap().encode().unwrap();
            let cursor = q::Cursor::decode(&wire, s.snapshot(), &query, None).unwrap();
            assert_eq!(
                s.page(&query, &q::PageRequest::new(1).unwrap().after(cursor), c).unwrap().ids,
                vec![cbvault::query::GameId(2)]
            );
            let mut scratch = Vec::new();
            let mut record = false;
            let mut before = false;
            let mut symbols = false;
            assert!(
                s.visit_annotations(
                    cbvault::query::GameId(1),
                    Demand::ALL,
                    &mut scratch,
                    |a| {
                        assert!(a.provenance.is_some());
                        match (a.attachment, a.value) {
                            (Attachment::Record, Value::Text("Café strategy")) => record = true,
                            (
                                Attachment::UnresolvedMove { stored_index: 0, placement: Placement::Before },
                                Value::Text("ab"),
                            ) => before = true,
                            (_, Value::Symbols(v)) => symbols = v.contains(&3),
                            _ => {}
                        }
                        Ok(())
                    },
                    c
                )
                .unwrap()
            );
            assert!(record && before && symbols);
            let mut observed = 0;
            s.visit_annotations(
                cbvault::query::GameId(1),
                Demand::default(),
                &mut scratch,
                |a| {
                    assert!(!matches!(a.value, Value::Text(_) | Value::Symbols(_) | Value::Symbol(_)));
                    observed += 1;
                    Ok(())
                },
                c,
            )
            .unwrap();
            assert_eq!(observed, 5);
            assert!(
                s.visit_annotations(
                    cbvault::query::GameId(3),
                    Demand::ALL,
                    &mut scratch,
                    |_| panic!("zero pointer must not visit"),
                    c
                )
                .unwrap()
            );
            let stop = || true;
            assert!(matches!(
                s.visit_annotations(
                    cbvault::query::GameId(1),
                    Demand::ALL,
                    &mut scratch,
                    |_| Ok(()),
                    q::Cancellation(Some(&stop))
                ),
                Err(NativeQueryError::Contract(q::QueryError::Cancelled))
            ));
        }
    }
}
#[test]
fn corrupt_referenced_annotations_are_not_absence_and_unrequested_reads_are_skipped() {
    let classic = classic_fixture(true);
    let native = native_fixture(true);
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let s = MetadataSession::new(&db).unwrap();
        let c = q::Cancellation::default();
        let req = q::PageRequest::new(20).unwrap().with_total();
        assert_eq!(s.page(&q::Query::new(q::Expr::True), &req, c).unwrap().exact_total, Some(3));
        let a = atom(Scope::Any, Criterion::Any);
        for e in [a.clone(), a.clone().negate()] {
            assert!(matches!(
                s.page(&q::Query::new(e), &req, c),
                Err(NativeQueryError::Contract(q::QueryError::Undecodable(_)))
            ));
        }
        assert_eq!(s.page(&q::Query::new(q::Expr::False.and(a)), &req, c).unwrap().exact_total, Some(0));
    }
}
