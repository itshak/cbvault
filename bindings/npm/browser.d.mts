export interface DatabaseInfo { generation: "classic" | "2CBH"; records: number }
export interface IdPage { ids: Uint32Array; total: bigint }
export type QueryAtom = { kind: "position"; board96: number[]; all_variations: boolean } | { kind: "elo"; side: "white" | "black"; min?: number; max?: number } | { kind: "text"; field: "white" | "black" | "event" | "site" | "eco" | "annotator" | "source"; mode: "prefix" | "contains" | "exact"; value: string };
export interface QueryPage extends IdPage { hasMore: boolean }
export interface OpeningRow { move: number | null; count: bigint; whiteWins: bigint; blackWins: bigint; draws: bigint; bothLost: bigint; unfinished: bigint; unscored: bigint; ratingSum: [bigint,bigint]; ratingCount: [bigint,bigint] }
export interface OpeningStatistics { total: bigint; rows: OpeningRow[] }
export interface DatabaseSession {
  info(): Promise<DatabaseInfo>;
  getPgn(id: number, annotations?: boolean): Promise<string>;
  queryFirstPage(atoms: QueryAtom[], limit: number): Promise<QueryPage>;
  queryNextPage(limit: number): Promise<QueryPage>;
  getStartBoard96(id: number): Promise<Uint8Array>;
  openingStatistics(board:Uint8Array, atoms?:QueryAtom[]): Promise<OpeningStatistics>;
  liveGameIds(first: number, last: number): Promise<Uint32Array>;
  getRecordJson(id: number): Promise<string>;
  getMoves(id: number): Promise<Uint16Array>;
  pageIds(offset: bigint, limit: number): Promise<IdPage>;
  exportPgn(ids: Iterable<number> | AsyncIterable<number>, options?: { signal?: AbortSignal; maxRecords?: number }): AsyncGenerator<Uint8Array>;
  close(): void;
}
export function openFiles(primary: string, files: Iterable<File>, options?: { signal?: AbortSignal }): Promise<DatabaseSession>;
