# PR 22 independent ownership audit

Authority: issue 23. Original PR a1fa58f9c89dd6700e0546bc8a6cc8e2993686da; base bf1f852e55857d2356bbeacfb3fdd33ae629f3b4. Exact reviewed remediation a5d1029bc3ea11036d5414e9a5553241cdf18674. Original four Tulio Vianna commits preserved. Maintainer remediation is separate.

| Contribution | Current and intended layer | Existing equivalent / actual reuse | Provenance, rationale, compatibility and migration |
|---|---|---|---|
| Dialog vocabulary, help, input checks, boxes, Text1/Text2 grouping | CBVault CLI annotations.rs, main.rs, search.rs | ChessDB typed Expr/RecordAtom; CBVault-specific UI | Contributor MIT code plus maintainer fixes. Preserve old CLI help and output; no shared dialog API. |
| Whole-word, folded text, presence, scope, three-valued evaluation | ChessDB and ChessDB Exec; CLI constructs existing predicates | Shared by native drivers | No new matching engine or duplicated shared semantics. |
| Six commentary symbols | CLI nag(), intended ChessDB logical notation | PlyByte pgn.rs symbolic() at 144ceb4d also maps !/?/!!/??/!?/?! | Contributor attribution preserved by Agent 2; exact helper and inverse in 9dc0225, consumer tests passed. Initial native golden PlyByte fixture failed compilation; corrected harness ef23263 passed run 49395078530. Owner now authorizes adoption; actual CBVault migration 66ed324 uses exact annotation-only pin and shared native checker, qualification 49408808392. Consolidated ChessDB dependency coordinated separately. No dependency on this extraction for PR acceptance. |
| Extra evaluation aliases, numeric NAG input, unsupported boxes | CBVault CLI | No demonstrated other consumer | Retain UI-specific spellings and validation. Reject unsupported phases/variation/position/960/deleted; no invented semantics. |
| Annotation decoding, attachments and error/provenance | CBVault format/bridge | ChessDB annotation kinds, Attachment, Truth and errors | Native storage and checked traversal stay native; no proprietary implementation extracted. |
| Native synthetic annotation cases and corruption | CBVault fixtures, CLI/native tests | Existing shared scope and inventory unit tests | Native construction remains driver-specific. Shared golden membership checker belongs to ChessDB Conformance; Agent 2 separate qualification. Expected IDs manually derived. |
| Contributor query benchmark | CBVault benches/query.rs | Existing shared execution | CLI mapping adds no library hot-path code. Keep benchmark native. |
| Explorer probe adapter 5863f53 (separate research, not PR) | CBVault callback and native walk; proof in ChessDB Exec ExactPositionProbe | Shared exact-position primitive | No skip of reached native corruption, no copy of shared algorithm, no new API; qualify against dependency-only B. |
| Typed dispatch f294974 (separate research) | CBVault native callback specialization | Existing typed shared kernels | No duplicate algorithms, public trait change, or new shared API. Test whether static dispatch reduces overhead; reject if adverse. |

No merge, approval, production pin promotion or publication.
