import type {DatabaseSession} from "./browser.mjs";
export interface NodeDatabaseSession extends Omit<DatabaseSession,"close"> {
  close(): Promise<void>;
}
export function openFiles(primary: string, files: string[], options?: { signal?: AbortSignal }): Promise<NodeDatabaseSession>;
