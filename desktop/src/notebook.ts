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
}

export function chooseNotebook(): Promise<Notebook | null> {
  return invoke("choose_notebook");
}

export function readNote(session: string, path: string): Promise<Note> {
  return invoke("read_note", { session, path });
}
