# Design

- Pin one ChessDB and one GigaChess source revision during development.
- A native session owns a snapshot, validates capabilities before scanning,
  and separates ID pages from per-record attributed witnesses.
- The decoded annotation frame is structurally validated before facts are
  emitted. Share its borrow with attachment resolution, cache the topology
  per record, reuse replay buffers per query, and preserve native error causes.
- Share alternative-path construction across replay, attachment and borrowed
  variation readers; preserve their distinct local/global ply state.
- Do not replace missing facts with false, undecodable facts with missing,
  or unsupported semantics with empty membership. A bounded early-stop query
  is not a complete source-integrity audit.
- Keep the remaining old search code only on this unreleasable integration
  branch while P0 supplies the missing common semantics. It must not ship as
  a compatibility layer.
- Rehearse packages with pinned locks and public fixtures only. No registry
  publication or production merge is authorized by this change.
