//! Generated cross-format annotation membership and borrowed evidence.
use cbvault::bridge::{Database, ReadMode};
use cbvault::query::{NativeQueryError, NativeQuerySession, contracts as q};
use cbvault_fixtures::{TempDb, classic, twocbh};
use gigachess::Board;
use q::annotation::{Attachment, Criterion, Demand, Kind, Placement, Predicate, Scope, Value};

fn classic_fixture(corrupt: bool, label: &str) -> TempDb {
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
    b.write(&format!("shared-annotation-classic-{label}"))
}
fn native_fixture(corrupt: bool, label: &str) -> TempDb {
    let temp = TempDb::create(&format!("shared-annotation-2cbh-{label}"));
    let mut b = twocbh::Builder::new();
    // This fixture contains no entity records. In 2CBH, zero is a real
    // entity index; absent references must be negative, including game tags.
    fn absent_entities(h: &mut [u8; 192]) {
        twocbh::set_entities(h, -1, -1, -1);
        twocbh::set_annotator(h, -1);
        twocbh::set_source(h, -1);
        twocbh::set_teams(h, -1, -1);
        h[0x50..0x58].copy_from_slice(&(-1i64).to_le_bytes());
    }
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
    absent_entities(b.annotated_game(moves, ann));
    let ann = b.annotations(&twocbh::annotations(&[(
        0,
        vec![twocbh::text_annotation(false, 0, "cafeteria"), twocbh::symbols_annotation(5, 0, 0)],
    )]));
    absent_entities(b.annotated_game(moves, ann));
    if corrupt {
        absent_entities(b.annotated_game(moves, 100_000_000));
    } else {
        absent_entities(b.game(moves));
    }
    b.write_to(&temp);
    temp
}
fn atom(scope: Scope, criterion: Criterion) -> q::Expr<q::RecordAtom> {
    q::Expr::atom(q::RecordAtom::Annotation(Predicate::new(scope, criterion)))
}
fn text(s: &str) -> Criterion {
    Criterion::Text { value: s.into(), mode: cbvault::query::TextMatch::Contains }
}
#[test]
fn annotation_membership_and_borrowed_evidence_both_native_formats() {
    let classic = classic_fixture(false, "membership");
    let native = native_fixture(false, "membership");
    for path in [classic.base(), native.base()] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(&path, mode).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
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
                s.page(&q::Query::new(atom(Scope::Initial, Criterion::Any)), &q::PageRequest::new(1).unwrap(), c),
                Err(NativeQueryError::Contract(q::QueryError::Unsupported(_)))
            ));
            use q::{Capabilities, annotation::Inventory};
            assert_eq!(s.capabilities().annotation_inventory(), Inventory::NativeSource);
            let query =
                q::Query::new(atom(Scope::Any, Criterion::Any)).with_annotation_inventory(Inventory::NativeSource);
            assert!(matches!(
                s.page(
                    &query.clone().with_annotation_inventory(Inventory::StoredLogical),
                    &q::PageRequest::new(1).unwrap(),
                    c
                ),
                Err(NativeQueryError::Contract(q::QueryError::Unsupported("required annotation inventory")))
            ));
            let p = s.page(&query, &q::PageRequest::new(1).unwrap().with_total(), c).unwrap();
            assert_eq!(p.exact_total, Some(2));
            let wire = p.next.unwrap().encode().unwrap();
            assert!(
                q::Cursor::decode(&wire, s.snapshot(), &q::Query::new(atom(Scope::Any, Criterion::Any)), None).is_err()
            );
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
    let classic = classic_fixture(true, "error");
    let native = native_fixture(true, "error");
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let s = NativeQuerySession::new(&db).unwrap();
        let c = q::Cancellation::default();
        let req = q::PageRequest::new(20).unwrap().with_total();
        assert_eq!(s.page(&q::Query::new(q::Expr::True), &req, c).unwrap().exact_total, Some(3));
        let a = atom(Scope::Any, Criterion::Any);
        for e in [a.clone(), a.clone().negate()] {
            assert!(matches!(s.page(&q::Query::new(e), &req, c), Err(NativeQueryError::Database(_))));
        }
        assert_eq!(s.page(&q::Query::new(q::Expr::False.and(a)), &req, c).unwrap().exact_total, Some(0));
    }
}

#[test]
fn shared_reader_validates_whole_frame_and_keeps_absolute_provenance() {
    for modern in [false, true] {
        let fixture = if modern { native_fixture(false, "provenance") } else { classic_fixture(false, "provenance") };
        let ext = if modern { ".2cba" } else { ".cba" };
        let moves_ext = if modern { ".2cbg" } else { ".cbg" };
        let file = std::fs::read(fixture.path(ext)).unwrap();
        // Annotation-only searches require neither the move stream nor PGN.
        let hidden = fixture.path(".moves.hidden");
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            std::fs::rename(fixture.path(moves_ext), &hidden).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
            let c = q::Cancellation::default();
            let mut scratch = Vec::new();
            let mut expected = Vec::new();
            db.visit_annotation_facts(1, &mut scratch, |f| {
                let item_base = if modern { 26 } else { 0 };
                expected.push(f.record_offset + item_base + u64::from(f.item_offset));
                Ok(())
            })
            .unwrap();
            let mut actual = Vec::new();
            s.visit_annotations(
                cbvault::query::GameId(1),
                Demand::ALL,
                &mut scratch,
                |a| {
                    let p = a.provenance.unwrap();
                    let at = usize::try_from(p.offset).unwrap();
                    let code = if modern {
                        u16::from_le_bytes(file[at..at + 2].try_into().unwrap())
                    } else {
                        u16::from(file[at + 3])
                    };
                    assert_eq!(p.code, code);
                    actual.push(p.offset);
                    Ok(())
                },
                c,
            )
            .unwrap();
            assert_eq!(actual, expected);
            let query = q::Query::new(atom(Scope::Any, Criterion::Any));
            assert_eq!(s.count(&query, c).unwrap(), 2);
            assert_eq!(s.count(&q::Query::new(atom(Scope::Any, Criterion::Any).negate()), c).unwrap(), 1);
            std::fs::rename(&hidden, fixture.path(moves_ext)).unwrap();
        }
    }
}

#[test]
fn modern_wrong_tag_unknown_type_and_missing_file_do_not_become_absence() {
    for fault in ["tag", "unknown", "missing"] {
        let fixture = native_fixture(false, fault);
        let db = Database::open(fixture.base()).unwrap();
        let offset = db.annotation_offset(&db.header_ref(1).unwrap()).unwrap() as usize;
        drop(db);
        if fault == "missing" {
            std::fs::remove_file(fixture.path(".2cba")).unwrap();
        } else {
            let mut file = std::fs::read(fixture.path(".2cba")).unwrap();
            if fault == "tag" {
                file[offset + 24..offset + 26].copy_from_slice(&0x1000u16.to_le_bytes());
            } else {
                let a = i32::from_le_bytes(file[offset + 8..offset + 12].try_into().unwrap()) as usize;
                let end = offset + 26 + a;
                // Last item in this fixture is a square annotation. Replace
                // its type while retaining a valid checksum and valid prefix.
                let db = Database::open(fixture.base()).unwrap();
                let mut offsets = Vec::new();
                db.visit_annotation_facts(1, &mut Vec::new(), |f| {
                    offsets.push(f.item_offset as usize);
                    Ok(())
                })
                .unwrap();
                drop(db);
                let last = offset + 26 + offsets.last().unwrap();
                file[last..last + 2].copy_from_slice(&0xffffu16.to_le_bytes());
                let replacement = twocbh::framed(0x2000, &file[offset + 26..end]);
                assert_eq!(replacement.len(), a + 34);
                file[offset..offset + replacement.len()].copy_from_slice(&replacement);
            }
            fixture.write(".2cba", &file);
        }
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
            let c = q::Cancellation::default();
            let query = atom(Scope::Any, Criterion::Any);
            assert_eq!(s.count(&q::Query::new(q::Expr::True), c).unwrap(), 3);
            for e in [query.clone(), query.clone().negate()] {
                assert!(s.count(&q::Query::new(e), c).is_err(), "{fault}");
            }
            assert!(
                s.visit_annotations(
                    cbvault::query::GameId(1),
                    Demand::ALL,
                    &mut Vec::new(),
                    |_| panic!("partial invalid frame delivered: {fault}"),
                    c
                )
                .is_err()
            );
        }
    }
}

#[test]
fn modern_zero_pointer_is_known_absence_without_annotation_member() {
    let temp = TempDb::create("shared-annotation-no-member");
    let mut b = twocbh::Builder::new();
    let moves = b.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    b.game(moves);
    b.write_to(&temp);
    assert!(!temp.path(".2cba").exists());
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(temp.base(), mode).unwrap();
        let s = NativeQuerySession::new(&db).unwrap();
        let c = q::Cancellation::default();
        assert_eq!(
            db.visit_annotation_facts(1, &mut Vec::new(), |_| panic!("zero pointer")).unwrap(),
            cbvault::bridge::AnnotationRead::Absent
        );
        assert_eq!(s.count(&q::Query::new(atom(Scope::Any, Criterion::Any).negate()), c).unwrap(), 1);
        assert_eq!(s.count(&q::Query::new(atom(Scope::Any, Criterion::Any)), c).unwrap(), 0);
    }
}

#[test]
fn canonical_nested_sibling_and_terminal_attachments() {
    // Explicit independently authored tree: main 1.e4 e5 2.Nf3 Nc6 3.d3;
    // alternatives 2.Bc4 Nf6 (2...Bc5 3.d3), 2.d4.
    use classic::Tok::{End, Mv, Var};
    let toks = [
        Mv("e2e4"),
        Mv("e7e5"),
        Var,
        Mv("g1f3"),
        Mv("b8c6"),
        Mv("d2d3"),
        End,
        Var,
        Mv("f1c4"),
        Var,
        Mv("g8f6"),
        End,
        Mv("f8c5"),
        Mv("d2d3"),
        End,
        Mv("d2d4"),
        End,
    ];
    let mut cb = classic::Builder::new();
    cb.game(&classic::move_record(0, None, None, &classic::encode(&Board::startpos(), &toks, 0, false)));
    let items = (-1..=10).map(|i| classic::text_item(i, i % 2 == 0, 42, &format!("index {i}"))).collect::<Vec<_>>();
    cb.annotations(&classic::annotation_items(1, &items));
    let classic = cb.write("annotation-nested-classic");
    let mut main = Board::startpos();
    let mut words = twocbh::words(&mut main, "e2e4 e7e5");
    let mut alt = main;
    let mut sibling = main;
    words.extend(twocbh::words(&mut main, "g1f3"));
    words.push(0xfffd);
    words.extend(twocbh::words(&mut main, "b8c6 d2d3"));
    words.push(0xffff);
    words.extend(twocbh::words(&mut alt, "f1c4"));
    words.push(0xfffd);
    let mut nested = alt;
    words.extend(twocbh::words(&mut alt, "g8f6"));
    words.push(0xfffd);
    words.push(0xffff);
    words.extend(twocbh::words(&mut nested, "f8c5 d2d3"));
    words.push(0xffff);
    words.extend(twocbh::words(&mut sibling, "d2d4"));
    words.push(0xffff);
    let modern = TempDb::create("annotation-nested-native");
    let mut nb = twocbh::Builder::new();
    let off = nb.moves(1, &words);
    let ann = nb.annotations(&twocbh::annotations(
        &(-1..=10)
            .map(|i| (i, vec![twocbh::text_annotation(i % 2 == 0, 0, &format!("index {i}"))]))
            .collect::<Vec<_>>(),
    ));
    nb.annotated_game(off, ann);
    nb.write_to(&modern);
    let expected: &[(&[u32], u32)] = &[
        (&[], 1),
        (&[], 2),
        (&[], 3),
        (&[], 4),
        (&[], 5),
        (&[2, 0], 3),
        (&[2, 0], 4),
        (&[2, 0, 1, 0], 4),
        (&[2, 0, 1, 0], 5),
        (&[2, 1], 3),
    ];
    // Independent PGN emission sequence: e4 e5 Nf3 (Bc4 Nf6
    // (Bc5 d3)) (d4) Nc6 d3. The native replay emits Nc6/d3 first.
    let modern_order = [0usize, 1, 2, 5, 6, 7, 8, 9, 3, 4];
    let modern_expected = modern_order.map(|i| expected[i]);
    for (fixture, modern_format) in [(&classic, false), (&modern, true)] {
        let expected = if modern_format { &modern_expected[..] } else { expected };
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
            let c = q::Cancellation::default();
            let mut got = Vec::new();
            s.visit_resolved_annotations(
                cbvault::query::GameId(1),
                Demand::ALL,
                &mut Vec::new(),
                |a| {
                    match a.attachment {
                        Attachment::Record => assert_eq!(a.value, Value::Text("index -1")),
                        Attachment::Move { path, ply, placement } => got.push((path.to_vec(), ply, placement)),
                        Attachment::UnresolvedMove { stored_index, .. } => assert_eq!(stored_index, 10),
                        _ => panic!("unexpected attachment"),
                    }
                    Ok(())
                },
                c,
            )
            .unwrap();
            assert_eq!(got.len(), expected.len());
            for (i, (actual, &(path, ply))) in got.iter().zip(expected).enumerate() {
                assert_eq!((&actual.0[..], actual.1), (path, ply), "index {i}");
                assert_eq!(actual.2, if i % 2 == 0 { Placement::Before } else { Placement::After });
                let m = db.resolve_annotation_move(1, i as u32).unwrap().unwrap();
                assert_eq!((&m.variation[..], m.ply), (path, ply));
            }
            assert!(db.resolve_annotation_move(1, 10).unwrap().is_none());
            use cbvault::bridge::AnnotationAttachment;
            use cbvault_format::game::annotations::Annotation;
            let mut seen = 0usize;
            let read = db
                .visit_resolved_annotation_facts(
                    1,
                    &mut Vec::new(),
                    |fact, target| {
                        let Annotation::Text { before, language, text } = fact.annotation else {
                            panic!("text expected")
                        };
                        assert_eq!(language, 0);
                        match fact.attachment {
                            AnnotationAttachment::Record => {
                                assert!(target.is_none());
                                assert_eq!(text, b"index -1");
                            }
                            AnnotationAttachment::StoredMove(i) => {
                                assert_eq!(before, i % 2 == 0);
                                assert_eq!(text, format!("index {i}").as_bytes());
                                if i == 10 {
                                    assert!(target.is_none());
                                } else {
                                    let target = target.unwrap();
                                    assert_eq!((target.variation.as_slice(), target.ply), expected[i as usize]);
                                    assert_eq!(
                                        target.stored_index,
                                        if modern_format { modern_order[i as usize] as u32 } else { i }
                                    );
                                }
                            }
                        }
                        seen += 1;
                        Ok(())
                    },
                    c,
                )
                .unwrap();
            assert_eq!(seen, 12);
            assert_eq!(read, cbvault::bridge::AnnotationRead::Present(12));
            let owned = db.playable_record(chessdb::GameId(1), &chessdb::record::Cancel::default()).unwrap();
            for (index, &(path, _)) in expected.iter().enumerate() {
                let mut line = &owned.record.game.line;
                for pair in path.as_chunks::<2>().0 {
                    line = &line.moves[pair[0] as usize].alternatives[pair[1] as usize];
                }
                let mv = db.resolve_annotation_move(1, index as u32).unwrap().unwrap();
                let node = &line.moves[mv.local_index as usize];
                assert_eq!(node.word, mv.word);
                let text = format!("index {index}");
                let comments = if index % 2 == 0 { &node.annotation.before } else { &node.annotation.after };
                assert!(comments.contains(&text), "missing comment at raw index {index}");
            }

            let mut tree = Vec::new();
            let start = db
                .visit_record_lines(
                    chessdb::GameId(1),
                    &mut cbvault::bridge::GameBuf::new(),
                    |path, line| {
                        tree.push((
                            path.to_vec(),
                            line.moves().map(|w| gigachess::Move::from_word(w).to_uci_string()).collect::<Vec<_>>(),
                        ));
                        Ok(())
                    },
                    c,
                )
                .unwrap();
            assert_eq!(start.to_board96().unwrap(), Board::startpos().to_board96().unwrap());
            tree.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(
                tree.iter()
                    .map(|(p, m)| (p.as_slice(), m.iter().map(String::as_str).collect::<Vec<_>>()))
                    .collect::<Vec<_>>(),
                vec![
                    (&[][..], vec!["e2e4", "e7e5", "g1f3", "b8c6", "d2d3"]),
                    (&[2, 0][..], vec!["f1c4", "g8f6"]),
                    (&[2, 0, 1, 0][..], vec!["f8c5", "d2d3"]),
                    (&[2, 1][..], vec!["d2d4"])
                ]
            );

            let calls = std::sync::atomic::AtomicUsize::new(0);
            let stop = || calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2;
            assert!(matches!(
                db.visit_resolved_annotation_facts(1, &mut Vec::new(), |_, _| Ok(()), q::Cancellation(Some(&stop))),
                Err(NativeQueryError::Contract(q::QueryError::Cancelled))
            ));
            let calls = std::sync::atomic::AtomicUsize::new(0);
            let stop = || calls.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= 2;
            assert!(matches!(
                db.visit_record_lines(
                    chessdb::GameId(1),
                    &mut cbvault::bridge::GameBuf::new(),
                    |_, _| Ok(()),
                    q::Cancellation(Some(&stop))
                ),
                Err(NativeQueryError::Contract(q::QueryError::Cancelled))
            ));

            let count = |scope, criterion| s.count(&q::Query::new(atom(scope, criterion)), c).unwrap();
            // The same raw numeric attachment coordinates denote different
            // moves in the two formats. In modern emission order index 4
            // is Nf6 (variation), index 9 is the final mainline d3.
            let (mainline, variation) = if modern_format { ("index 9", "index 4") } else { ("index 4", "index 9") };
            assert_eq!(count(Scope::MainlineMove, text(mainline)), 1);
            assert_eq!(count(Scope::VariationMove, text(mainline)), 0);
            assert_eq!(count(Scope::VariationMove, text(variation)), 1);
            assert_eq!(count(Scope::MainlineMove, text(variation)), 0);
            // Unknown attachment is not evidence for a negative scoped query.
            let neg = q::Query::new(atom(Scope::VariationMove, text("index 10")).negate());
            assert_eq!(s.count(&neg, c).unwrap(), 0);
        }
    }
}

#[test]
fn native_kind_inventory_and_opaque_coverage() {
    // Payloads for kinds below are framing fixtures, not proprietary
    // semantic interpretations. Only native kind presence is asserted.
    let mut codes = vec![
        (7, vec![0; 4], Kind::Clock),
        (0x14, vec![0], Kind::PawnStructure),
        (0x15, vec![0; 4], Kind::PiecePath),
        (0x16, vec![0; 4], Kind::Clock),
        (0x17, vec![0; 4], Kind::Clock),
        (0x18, vec![0], Kind::CriticalPosition),
        (0x20, vec![0; 8], Kind::Multimedia),
        (0x21, vec![0; 6], Kind::Evaluation),
        (0x22, vec![0; 4], Kind::Medal),
        (0x25, vec![0; 4], Kind::Multimedia),
        (0x26, vec![0; 5], Kind::Evaluation),
    ];
    let mut training = vec![1, 1];
    training.extend(1i32.to_le_bytes());
    training.extend([0; 15]);
    codes.push((9, training, Kind::Training));
    let a = TempDb::create("annotation-kind-modern");
    let mut nb = twocbh::Builder::new();
    let moves = nb.moves(1, &twocbh::words(&mut Board::startpos(), "e2e4"));
    let modern_items = codes
        .iter()
        .map(|(code, data, _)| {
            let mut v = (*code as u16).to_le_bytes().to_vec();
            v.extend(data);
            v
        })
        .chain([
            twocbh::text_annotation(false, 0, "kind"),
            twocbh::symbols_annotation(1, 0, 0),
            twocbh::squares_annotation(&[(2, "a1")]),
            twocbh::arrows_annotation(&[(2, "a1", "a2")]),
        ])
        .collect::<Vec<_>>();
    let ann = nb.annotations(&twocbh::annotations(&[(0, modern_items)]));
    nb.annotated_game(moves, ann);
    nb.game(moves);
    nb.write_to(&a);
    let mut cb = classic::Builder::new();
    let stream = classic::encode(&Board::startpos(), &[classic::Tok::Mv("e2e4"), classic::Tok::End], 0, false);
    let moves = classic::move_record(0, None, None, &stream);
    cb.game(&moves);
    let items = codes
        .iter()
        .map(|(code, data, _)| (0, *code, data.clone()))
        .chain([
            (0, 0x0a, vec![0]),
            (0, 0x0b, vec![0]),
            classic::text_item(0, false, 42, "kind"),
            classic::symbols_item(0, 1, 0, 0),
            classic::squares_item(0, &[(2, 1)]),
            (0, 5, vec![2, 1, 2]),
        ])
        .collect::<Vec<_>>();
    cb.annotations(&classic::annotation_items(1, &items));
    cb.game(&moves);
    cb.game(&moves);
    cb.annotations(&classic::annotation_items(3, &[(0, 0xee, vec![1, 2, 3])]));
    let b = cb.write("annotation-kind-classic");
    let kinds = [
        Kind::Text,
        Kind::Symbol,
        Kind::ColoredSquare,
        Kind::ColoredArrow,
        Kind::Training,
        Kind::Multimedia,
        Kind::PawnStructure,
        Kind::PiecePath,
        Kind::CriticalPosition,
        Kind::Medal,
        Kind::Clock,
        Kind::Evaluation,
    ];
    for (fixture, classic) in [(&a, false), (&b, true)] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
            let c = q::Cancellation::default();
            for kind in kinds {
                let e = atom(Scope::Any, Criterion::Kind(kind));
                assert_eq!(
                    s.search_ids(&q::Query::new(e.clone()), c).unwrap().0,
                    vec![cbvault::query::GameId(1)],
                    "{kind:?}"
                );
                assert_eq!(
                    s.search_ids(&q::Query::new(e.negate()), c).unwrap().0,
                    vec![cbvault::query::GameId(2)],
                    "{kind:?} negative"
                );
            }
            assert_eq!(
                s.count(&q::Query::new(atom(Scope::Any, Criterion::Any)), c).unwrap(),
                if classic { 2 } else { 1 }
            );
        }
    }
}

#[test]
fn custom_start_nulls_and_boolean_position_material() {
    use gigachess::{Color, Role};
    let pieces = [("e8", Role::King, Color::Black), ("e2", Role::Pawn, Color::White), ("e1", Role::King, Color::White)];
    let board = gigachess::fen::parse_fen("4k3/8/8/8/8/8/4P3/4K3 w - - 0 10").unwrap();
    let mut setup = classic::start_position(&pieces, false, 0, 0);
    setup[3] = 10;
    let toks = [
        classic::Tok::Mv("--"),
        classic::Tok::Mv("e8d8"),
        classic::Tok::Mv("e2e4"),
        classic::Tok::Mv("--"),
        classic::Tok::End,
    ];
    let rec = classic::move_record(0x40 | 4, Some(&setup), None, &classic::encode(&board, &toks, 4, false));
    let mut cb = classic::Builder::new();
    cb.game(&rec);
    cb.annotations(&classic::annotation_items(
        1,
        &[classic::text_item(0, true, 42, "first"), classic::text_item(3, false, 42, "last")],
    ));
    cb.game(&rec);
    let a = cb.write("annotation-custom-classic");
    use cbvault_chess::movetable::{Color as MColor, Piece as MPiece, encode_piece_word};
    let mut words = vec![
        0xfffb,
        10,
        0,
        0,
        encode_piece_word(MColor::Black, MPiece::King, 60).unwrap(),
        encode_piece_word(MColor::White, MPiece::Pawn, 12).unwrap(),
        encode_piece_word(MColor::White, MPiece::King, 4).unwrap(),
        0xfffc,
    ];
    words.extend(twocbh::words(&mut { board }, "-- e8d8 e2e4 --"));
    let b = TempDb::create("annotation-custom-modern");
    let mut nb = twocbh::Builder::new();
    let moves = nb.moves(1, &words);
    let ann = nb.annotations(&twocbh::annotations(&[
        (0, vec![twocbh::text_annotation(true, 0, "first")]),
        (3, vec![twocbh::text_annotation(false, 0, "last")]),
    ]));
    nb.annotated_game(moves, ann);
    nb.game(moves);
    nb.write_to(&b);
    for fixture in [&a, &b] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
            let c = q::Cancellation::default();
            let mut got = Vec::new();
            s.visit_resolved_annotations(
                cbvault::query::GameId(1),
                Demand::ALL,
                &mut Vec::new(),
                |a| {
                    if let Attachment::Move { path, ply, placement } = a.attachment {
                        assert!(path.is_empty());
                        got.push((ply, placement));
                    } else {
                        panic!("unresolved custom start");
                    }
                    Ok(())
                },
                c,
            )
            .unwrap();
            assert_eq!(got, [(1, Placement::Before), (4, Placement::After)]);
            let exists = |b| {
                q::Expr::atom(q::RecordAtom::Exists(
                    q::PositionSearch::new(
                        b,
                        q::Window::new(10, 11, 1, cbvault::query::MoveNumbering::Fen, q::VariationScope::Mainline)
                            .unwrap(),
                    )
                    .unwrap(),
                ))
            };
            let pos = exists(q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
                cbvault::query::parse_fragment("Pe4").unwrap(),
            ))));
            let material = exists(q::Expr::atom(q::BoardAtom::Material(q::MaterialCondition {
                white: q::SideMaterial { pawns: Some(q::Count::exactly(1)), ..Default::default() },
                black: q::SideMaterial { pawns: Some(q::Count::exactly(0)), ..Default::default() },
                ..Default::default()
            })));
            let ann = atom(Scope::MainlineMove, text("last"));
            let win = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Score(q::Score::WhiteWin)));
            let loss = q::Expr::atom(q::RecordAtom::Metadata(q::MetadataAtom::Score(q::Score::BlackWin)));
            assert_eq!(s.count(&q::Query::new(win.clone().and(ann.clone())), c).unwrap(), 1);
            assert_eq!(s.count(&q::Query::new(loss.and(ann.clone())), c).unwrap(), 0);
            let predicate = pos.clone().and(material.clone()).and(ann.clone()).and(win);
            assert_eq!(s.search_ids(&q::Query::new(predicate.clone()), c).unwrap().0, vec![cbvault::query::GameId(1)]);
            assert_eq!(
                s.search_ids(&q::Query::new(pos.clone().and(material).and(ann.negate())), c).unwrap().0,
                vec![cbvault::query::GameId(2)]
            );
            let w = s
                .record_witnesses(
                    cbvault::query::GameId(1),
                    &q::Query::new(predicate).with_projection(q::Projection::FirstWitnessPerClause),
                    c,
                )
                .unwrap()
                .unwrap();
            assert_eq!(w.len(), 2);
            assert!(w.iter().any(|w| w.ply == 3));
            let stop = || true;
            assert!(matches!(
                s.visit_resolved_annotations(
                    cbvault::query::GameId(1),
                    Demand::ALL,
                    &mut Vec::new(),
                    |_| Ok(()),
                    q::Cancellation(Some(&stop))
                ),
                Err(NativeQueryError::Contract(q::QueryError::Cancelled))
            ));
        }
    }
}

#[cfg(unix)]
#[test]
fn wide_classic_annotation_zero_low_word_is_not_absent() {
    use std::io::{Seek, SeekFrom, Write};
    let fixture = classic_fixture(false, "wide");
    let db = Database::open(fixture.base()).unwrap();
    let h = db.header_ref(1).unwrap();
    let move_at = db.move_offset(&h).unwrap();
    let old = db.annotation_offset(&h).unwrap() as usize;
    drop(db);
    let mut cba = std::fs::read(fixture.path(".cba")).unwrap();
    let size = u32::from_be_bytes(cba[old + 10..old + 14].try_into().unwrap()) as usize;
    let rec = cba[old..old + size].to_vec();
    cba.clear();
    let wide = 1u64 << 32;
    // Sparse file: only one small record is written at 4 GiB.
    let mut f = std::fs::OpenOptions::new().write(true).open(fixture.path(".cba")).unwrap();
    f.seek(SeekFrom::Start(wide)).unwrap();
    f.write_all(&rec).unwrap();
    drop(f);
    let mut cbh = std::fs::read(fixture.path(".cbh")).unwrap();
    // First physical game follows the 46-byte header (see fixture builder).
    let head = cbh.len() - 3 * 46;
    cbh[head + 5..head + 9].fill(0);
    fixture.write(".cbh", &cbh);
    let mut cbj = vec![0; 32 + 120];
    cbj[..4].copy_from_slice(&11u32.to_le_bytes());
    cbj[4..8].copy_from_slice(&120u32.to_le_bytes());
    cbj[8..12].copy_from_slice(&1u32.to_le_bytes());
    cbj[32 + 0x0c..32 + 0x14].copy_from_slice(&wide.to_be_bytes());
    cbj[32 + 0x1e..32 + 0x26].copy_from_slice(&move_at.to_be_bytes());
    fixture.write(".cbj", &cbj);
    for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
        let db = Database::open_with_mode(fixture.base(), mode).unwrap();
        assert_eq!(db.annotation_offset(&db.header_ref(1).unwrap()).unwrap(), wide);
        let s = NativeQuerySession::new(&db).unwrap();
        let mut offsets = Vec::new();
        s.visit_annotations(
            cbvault::query::GameId(1),
            Demand::ALL,
            &mut Vec::new(),
            |a| {
                offsets.push(a.provenance.unwrap().offset);
                Ok(())
            },
            q::Cancellation::default(),
        )
        .unwrap();
        assert_eq!(offsets.len(), 5);
        assert!(offsets.iter().all(|&p| p > wide));
    }
}

#[test]
fn grouped_annotation_predicates_preserve_truth_and_required_errors() {
    for fixture in [classic_fixture(false, "batch"), native_fixture(false, "batch")] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let s = NativeQuerySession::new(&db).unwrap();
            let c = q::Cancellation::default();
            let text_cafe = atom(Scope::Any, text("cafe"));
            let symbol = atom(Scope::Any, Criterion::Symbol(3));
            let mainline = atom(Scope::MainlineMove, Criterion::Kind(Kind::Text));
            let variation = atom(Scope::VariationMove, Criterion::Any);
            let ids = |e| s.search_ids(&q::Query::new(e), c).unwrap().0;
            assert_eq!(ids(text_cafe.clone().and(symbol.clone())), [cbvault::query::GameId(1)]);
            assert_eq!(ids(text_cafe.clone().and(symbol.negate())), [cbvault::query::GameId(2)]);
            assert_eq!(
                ids(mainline.clone().and(variation.negate())),
                [cbvault::query::GameId(1), cbvault::query::GameId(2)]
            );
            assert_eq!(ids(text_cafe.and(mainline)), [cbvault::query::GameId(1), cbvault::query::GameId(2)]);
        }
    }
    for fixture in [classic_fixture(true, "batch-corrupt"), native_fixture(true, "batch-corrupt")] {
        let db = Database::open(fixture.base()).unwrap();
        let s = NativeQuerySession::new(&db).unwrap();
        let a = atom(Scope::Any, Criterion::Any);
        let b = atom(Scope::Any, Criterion::Symbol(3));
        assert!(matches!(
            s.search_ids(&q::Query::new(a.clone().or(b)), q::Cancellation::default()),
            Err(NativeQueryError::Database(_))
        ));
        assert!(s.search_ids(&q::Query::new(q::Expr::True.or(a)), q::Cancellation::default()).is_ok());
    }
}

#[test]
fn owned_logical_records_are_available_without_a_destination_engine() {
    use chessdb::{
        GameId,
        record::{Cancel, Error, records::PlayableRecord},
    };
    let classic = classic_fixture(false, "owned-record");
    let native = native_fixture(false, "owned-record");
    for path in [classic.base(), native.base()] {
        let db = Database::open(path).unwrap();
        let c = Cancel::default();
        let result = db.playable_record(GameId(1), &c).unwrap();
        let record: PlayableRecord = result.record;
        assert_eq!(record.game.header.id, GameId(1));
        assert_eq!(record.attributes.provenance.as_ref().and_then(|p| p.source_record()), Some(GameId(1)));
        assert_eq!(record.game.line.moves.len(), 1);
        assert_eq!(record.game.line.initial_comments, ["Café strategy"]);
        let node = &record.game.line.moves[0];
        assert_eq!(node.annotation.before, ["ab"]);
        assert_eq!(node.annotation.after, ["cd"]);
        assert_eq!(node.annotation.nags, [3]);
        assert_eq!(result.coverage.source_items, 5);
        assert_eq!(result.coverage.text_items, 3);
        assert_eq!(result.coverage.symbol_items, 1);
        assert_eq!(result.coverage.unrepresented_items, 1);
        assert!(result.coverage.metadata_coverage_incomplete);
        for id in [GameId(0), GameId(u64::MAX)] {
            assert!(matches!(db.playable_record(id, &c), Err(Error::NotFound)));
        }
        c.cancel();
        assert!(matches!(db.playable_record(GameId(1), &c), Err(Error::Cancelled)));
    }
}

#[test]
fn scoped_application_read_profile_preserves_native_coverage_and_snapshot() {
    use chessdb::{
        GameId,
        read::{
            ClassifiedError, Consistency, Database as ReadDatabase, ErrorKind, OpeningCount, OpeningRows,
            OpeningStatistics, ProjectionCoverage, RecordBrowse, RecordRead, SearchCount, Session,
        },
        record::Cancel,
    };
    for f in [classic_fixture(false, "scoped-read"), native_fixture(false, "scoped-read")] {
        let db = Database::open(f.base()).unwrap();
        let cancel = Cancel::default();
        let cursor = ReadDatabase::read(&db, &cancel, |s| {
            assert_eq!(s.consistency(), Consistency::ImmutableByContract);
            let query = q::Query::new(q::Expr::True);
            assert_eq!(s.query_count(&query)?, 3);
            let p = s.browse(q::Eligibility::Games, &q::PageRequest::new(1)?)?;
            assert_eq!(p.ids, [GameId(1)]);
            assert_eq!(p.exact_total, None);
            let mut scratch = Default::default();
            let r = s.read_record(GameId(1), &mut scratch)?;
            assert_eq!(r, db.playable_record(GameId(1), &cancel)?);
            assert_eq!(r.coverage.summary().inventory(), q::annotation::Inventory::NativeSource);
            assert_eq!(s.read_record(GameId(0), &mut scratch).unwrap_err().kind(), ErrorKind::Missing);
            let target = q::ExactPosition::from_board(&Board::startpos());
            assert_eq!(OpeningCount::opening_count(s, &query, &target)?, 3);
            assert_eq!(OpeningStatistics::opening_statistics(s, &query, &target)?.total, 3);
            assert_eq!(OpeningRows::opening_rows(s, &query, &target, &q::PageRequest::new(1)?)?.page.ids, [GameId(1)]);
            Ok(p.next.unwrap())
        })
        .unwrap();
        let db2 = Database::open(f.base()).unwrap();
        ReadDatabase::read(&db2, &cancel, |s| {
            assert_eq!(
                s.browse(q::Eligibility::Games, &q::PageRequest::new(1)?.after(cursor.clone())).unwrap_err().kind(),
                ErrorKind::StaleCursor
            );
            Ok(())
        })
        .unwrap();
        ReadDatabase::read(&db, &cancel, |s| {
            assert_eq!(s.browse(q::Eligibility::Games, &q::PageRequest::new(1)?.after(cursor))?.ids, [GameId(2)]);
            cancel.cancel();
            assert_eq!(
                s.browse(q::Eligibility::Games, &q::PageRequest::count_only()).unwrap_err().kind(),
                ErrorKind::Cancelled
            );
            assert_eq!(s.read_record(GameId(1), &mut Default::default()).unwrap_err().kind(), ErrorKind::Cancelled);
            Ok(())
        })
        .unwrap();
    }
}

// Shared conformance fixture: ChessDB ef232632366015ea5b7051640f2d91eb446d2b6e.
#[test]
fn shared_golden_annotation_query_pages_native() {
    use chessdb::{GameId, annotation::Inventory, read::ErrorKind};
    use chessdb_conformance::{GoldenAnnotationOutcome as O, GoldenAnnotationQuery as G, check_annotation_query};
    // Reuse independently authored native fixture: 1 has Café + NAG3,
    // 2 cafeteria + NAG5, 3 known empty. All three play e4.
    for fixture in [classic_fixture(false, "golden-pages"), native_fixture(false, "golden-pages")] {
        for mode in [ReadMode::MappedPreferred, ReadMode::Positioned] {
            let db = Database::open_with_mode(fixture.base(), mode).unwrap();
            let any = atom(Scope::Any, Criterion::Any);
            let cafe = atom(Scope::Any, text("cafe"));
            let word = atom(Scope::Any, Criterion::WholeWord("cafe".into()));
            let nag = atom(Scope::Any, Criterion::Symbol(3));
            let e4 = q::Expr::atom(q::RecordAtom::Exists(
                q::PositionSearch::new(
                    q::Expr::atom(q::BoardAtom::Fragment(q::FragmentCondition::new(
                        cbvault::query::parse_fragment("Pe4").unwrap(),
                    ))),
                    q::Window::new(1, 40, 1, cbvault::query::MoveNumbering::Relative, q::VariationScope::Mainline)
                        .unwrap(),
                )
                .unwrap(),
            ));
            for (expr, ids) in [
                (cafe.clone(), vec![1, 2]),
                (word, vec![1]),
                (any.clone().negate(), vec![3]),
                (cafe.clone().and(nag.clone()), vec![1]),
                (cafe.clone().and(nag.clone().negate()), vec![2]),
                (nag.or(any.clone().negate()), vec![1, 3]),
                (cafe.clone().and(e4.clone()), vec![1, 2]),
                (cafe.and(e4.negate()), vec![]),
                (atom(Scope::Any, Criterion::Symbol(999)), vec![]),
            ] {
                let query = q::Query::new(expr).with_annotation_inventory(Inventory::NativeSource);
                let ids: Vec<_> = ids.into_iter().map(GameId).collect();
                check_annotation_query(&db, &G { query: &query, outcome: O::Ids(&ids) }).unwrap();
            }
            let query = q::Query::new(any).with_annotation_inventory(Inventory::StoredLogical);
            check_annotation_query(&db, &G { query: &query, outcome: O::Error(ErrorKind::Unsupported) }).unwrap();
        }
    }
    // A no-hit query necessarily reaches the corrupt third record, including
    // uncounted pages. Do not require corruption from an intentionally skipped suffix.
    for fixture in [classic_fixture(true, "golden-error"), native_fixture(true, "golden-error")] {
        let db = Database::open(fixture.base()).unwrap();
        let query =
            q::Query::new(atom(Scope::Any, Criterion::Symbol(999))).with_annotation_inventory(Inventory::NativeSource);
        check_annotation_query(&db, &G { query: &query, outcome: O::Error(ErrorKind::Corrupt) }).unwrap();
    }
}
