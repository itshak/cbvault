# Native owned logical record API

Database::playable_record(GameId, &Cancel) returns a ChessDB PlayableRecord together with mandatory native coverage. NativeRecordReader reuses scratch, and stream_playable_records provides bounded record delivery. There is no PGN intermediate and no PlyByte dependency. Unsupported facts, relocation, language and symbol role losses are explicitly recorded; this is not lossless proprietary conversion.

## Coordination

Implements the recovered logical-record portion of [ChessDB establish-universal-database-api](https://github.com/itshak/chessdb/tree/2ec6cbd3d61c6aab81bbffdf281bf7ccb6a8a69f/openspec/changes/establish-universal-database-api). Development only; pinned ChessDB recovery 159dcd4c05a2307db74c1ddb925409e3d0f7380e. The 11 local annotation integration tests passed with the recovered model. Full interoperability, fidelity and performance qualification remain open.
