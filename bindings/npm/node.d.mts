import type {DatabaseSession} from "./browser.mjs";
export interface NodeDatabaseSession extends Omit<DatabaseSession,"close"> {
  close(): Promise<void>;
}
export function openFiles(primary: string, files: string[], options?: { signal?: AbortSignal; legacyEncoding?: "windows-1252" | "windows-1253" }): Promise<NodeDatabaseSession>;
export function openPath(primaryPath: string, options?: { signal?: AbortSignal; legacyEncoding?: "windows-1252" | "windows-1253" }): Promise<NodeDatabaseSession>;
