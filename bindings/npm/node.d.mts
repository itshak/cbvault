import type {DatabaseInfo, IdPage, QueryAtom, QueryPage, OpeningStatistics} from "./browser.mjs";
export interface NodeDatabaseSession {
  info(): DatabaseInfo;
  getPgn(id: number, annotations?: boolean): string;
  queryFirstPage(atoms: QueryAtom[], limit: number): QueryPage;
  queryNextPage(limit: number): QueryPage;
  getStartBoard96(id: number): Uint8Array;
  openingStatistics(board:Uint8Array, atoms?:QueryAtom[]): OpeningStatistics;
  getRecordJson(id: number): string;
  getMoves(id: number): Uint16Array;
  pageIds(offset: bigint, limit: number): IdPage;
  exportPgn(ids: Iterable<number> | AsyncIterable<number>, options?: { signal?: AbortSignal; maxRecords?: number }): AsyncGenerator<Uint8Array>;
  close(): void;
}
export function openFiles(primary: string, files: string[]): Promise<NodeDatabaseSession>;
