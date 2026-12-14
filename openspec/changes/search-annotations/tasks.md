# Tasks

## 1. Evidence
- [ ] 1.1 Build a nine-game local ChessBase database with one controlled annotation per game; record which games five searches match (exact membership)
- [ ] 1.2 Settle the open points listed in the proposal and record them in `docs/search.md`
- [ ] 1.3 Confirm the deleted flag on classic and 2CBH, or keep `--deleted` unsupported

## 2. CLI
- [ ] 2.1 Parse `--annotation-text`, `--whole-word`, `--symbols`, `--annotations`, `--deleted` in `crates/cbvault-cli/src/search.rs`
- [ ] 2.2 Build canonical ChessDB expressions; refuse unsupported boxes with typed errors
- [ ] 2.3 Update `search --help`

## 3. Tests
- [ ] 3.1 Synthetic classic and 2CBH fixtures reproducing the evidence cases
- [ ] 3.2 Exact ordered-membership and witness tests per box
- [ ] 3.3 CLI tests: options reach the query, errors and exit codes, JSON output
- [ ] 3.4 Existing CLI baseline comparison unchanged

## 4. Performance
- [ ] 4.1 Criterion bench for annotation queries
- [ ] 4.2 Paired run of existing searches against the base revision

## 5. Docs and provenance
- [ ] 5.1 `docs/search.md`, `docs/search-guide.md`, `docs/search-roadmap.md`
- [ ] 5.2 `docs/provenance.md`, CHANGELOG
- [ ] 5.3 `openspec validate search-annotations --strict`
