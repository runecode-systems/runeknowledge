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

export type SearchHit = { path: string } & (
  { kind: "body"; line: number; excerpt: string }
  | { kind: "filename" | "folder" }
);

export interface SearchResults {
  session: string;
  generation: number;
  hits: SearchHit[];
  incomplete: boolean;
  truncated: boolean;
}

export function searchNotebook(session: string, order: number, phrase: string): Promise<SearchResults> {
  return invoke("search_notebook", { session, order, phrase });
}

export function showSource(session: string, generation: number, ordinal: number, order: number):
  Promise<Note & { generation: number; ordinal: number; line: number | null }> {
  return invoke("show_source", { session, generation, ordinal, order });
}

export interface Backlinks {
  session: string;
  path: string;
  hits: { path: string; line: number }[];
  truncated: boolean;
}

export function noteBacklinks(session: string, path: string): Promise<Backlinks> {
  return invoke("note_backlinks", { session, path });
}
