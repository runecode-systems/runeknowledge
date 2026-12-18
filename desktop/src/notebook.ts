import { invoke } from "@tauri-apps/api/core";

export interface Notebook {
  session: string;
  label: string;
  paths: string[];
  diagnosticCount: number;
}

export interface Note {
  session: string;
  path: string;
  content: string;
  revision: string | null;
  sameBase: boolean;
}

export function chooseNotebook(): Promise<Notebook | null> {
  return invoke("choose_notebook");
}

export function readNote(session: string, path: string, order: number, recover?: string): Promise<Note> {
  return invoke("read_note", { session, path, order, ...(recover === undefined ? {} : { recover }) });
}

export interface SaveRequest {
  session: string;
  path: string;
  revision: string;
  source: string;
}

export function saveNote(request: SaveRequest): Promise<Omit<SaveRequest, "source"> & {
  outcome: "committed" | "unchanged" | "busy" | "precommit_failure" | "stale" | "invalidated"
    | "unknown" | "committed_durability_unconfirmed";
}> {
  return invoke("save_note", { ...request });
}
