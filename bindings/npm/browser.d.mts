export interface DatabaseInfo { generation: "classic" | "2CBH"; records: number }
export interface IdPage { ids: Uint32Array; total: bigint }
export type QueryAtom = { kind: "elo"; side: "white" | "black"; min?: number; max?: number } | { kind: "text"; field: "white" | "black" | "event" | "site" | "eco" | "annotator" | "source"; mode: "prefix" | "contains" | "exact"; value: string };
export interface QueryPage extends IdPage { hasMore: boolean }
export interface DatabaseSession {
  info(): Promise<DatabaseInfo>;
  getPgn(id: number, annotations?: boolean): Promise<string>;
  queryFirstPage(atoms: QueryAtom[], limit: number): Promise<QueryPage>;
  queryNextPage(limit: number): Promise<QueryPage>;
  getRecordJson(id: number): Promise<string>;
  getMoves(id: number): Promise<Uint16Array>;
  pageIds(offset: bigint, limit: number): Promise<IdPage>;
  close(): void;
}
export function openFiles(primary: string, files: Iterable<File>, options?: { signal?: AbortSignal }): Promise<DatabaseSession>;
