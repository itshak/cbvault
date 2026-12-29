export interface DatabaseInfo { generation: "classic" | "2CBH"; records: number }
export interface IdPage { ids: Uint32Array; total: bigint }
export interface DatabaseSession {
  info(): Promise<DatabaseInfo>;
  getPgn(id: number, annotations?: boolean): Promise<string>;
  getMoves(id: number): Promise<Uint16Array>;
  pageIds(offset: bigint, limit: number): Promise<IdPage>;
  close(): void;
}
export function openFiles(primary: string, files: Iterable<File>, options?: { signal?: AbortSignal }): Promise<DatabaseSession>;
