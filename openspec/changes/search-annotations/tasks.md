# Tasks

## 1. Evidence
- [x] 1.1 Record ChessBase totals for five Annotations searches on the local Mega Database 2026; run the same queries with CBVault and classify every difference record by record
- [x] 1.2 Settle the open points listed in the proposal and record them in `docs/search.md`
- [x] 1.3 Keep Deleted unsupported (the native session selects active records only)

## 2. CLI
- [x] 2.1 Parse `--annotation-text`, `--whole-word`, `--symbols`, `--annotations` (`crates/cbvault-cli/src/annotations.rs`, wired in `search.rs`)
- [x] 2.2 Build canonical ChessDB expressions; refuse unsupported boxes with typed errors
- [x] 2.3 Add the `search --help annotations` topic; keep `search --help` byte-identical

## 3. Tests
- [x] 3.1 Synthetic classic and 2CBH fixtures reproducing the evidence cases
- [x] 3.2 Exact expression per box (unit) and exact ordered membership per box on both formats (CLI); witnesses come from the existing shared annotation tests
- [x] 3.3 CLI tests: options reach the query, errors and exit codes, JSON output
- [x] 3.4 Existing CLI baseline comparison unchanged (21/21 cases equal against bf1f852)

## 4. Performance
- [x] 4.1 Criterion bench for annotation queries
- [x] 4.2 Paired run of existing searches against the base revision

## 5. Docs and provenance
- [x] 5.1 `docs/search.md`, `docs/search-guide.md`, `docs/search-roadmap.md`
- [x] 5.2 `docs/provenance.md`, CHANGELOG
- [x] 5.3 `openspec validate search-annotations --strict`
