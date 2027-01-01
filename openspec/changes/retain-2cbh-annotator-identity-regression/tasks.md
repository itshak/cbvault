## 1. Generated test retention

- [x] Build synthetic distinct player/annotator cases using the existing MIT fixture builder.
- [x] Exercise both mapping modes and compare raw references, resolved metadata, logical records, ordinary/extended PGN and canonical query answers.
- [x] Exact targeted Linux regression on CBVault 0.10.1 source: `cargo test --offline --locked -p cbvault --test twocbh_annotator_identity -- --nocapture` (Rust 1.100.1, 1 passed, 0 failed).
- [ ] Run the ordinary cross-platform correctness gate before accepting the next planned release.
- [ ] Archive this test-only change after acceptance; do not publish solely for this regression.
