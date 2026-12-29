import type {DatabaseInfo, IdPage, QueryAtom, QueryPage} from "./browser.mjs";
export interface NodeDatabaseSession {
  info(): DatabaseInfo;
  getPgn(id: number, annotations?: boolean): string;
  queryFirstPage(atoms: QueryAtom[], limit: number): QueryPage;
  queryNextPage(limit: number): QueryPage;
  getRecordJson(id: number): string;
  getMoves(id: number): Uint16Array;
  pageIds(offset: bigint, limit: number): IdPage;
  close(): void;
}
export function openFiles(primary: string, files: string[]): Promise<NodeDatabaseSession>;
