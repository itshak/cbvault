import type {DatabaseInfo, IdPage} from "./browser.mjs";
export interface NodeDatabaseSession {
  info(): DatabaseInfo;
  getPgn(id: number, annotations?: boolean): string;
  getMoves(id: number): Uint16Array;
  pageIds(offset: bigint, limit: number): IdPage;
  close(): void;
}
export function openFiles(primary: string, files: string[]): Promise<NodeDatabaseSession>;
