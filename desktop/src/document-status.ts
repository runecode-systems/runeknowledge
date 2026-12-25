import { publicationPaused } from "./notebook";
import { exactSource } from "./source-edit";
import type { EditorDocument } from "./useNotebookDocuments";

export function documentStatus(doc?: EditorDocument) {
  if (!doc?.note && !doc?.draft) return "";
  if (doc.saving || (doc.recovering && doc.draft?.result === "committed")) return "Saving";
  const result = doc.draft?.result;
  if (result || publicationPaused(doc.note)) return "Saving paused";
  if (doc.note?.recovery?.status === "ready" && doc.note.recovery.draft && !doc.draft) {
    return doc.note.recovery.draft.matchesBase ? "Unsaved" : "Saving paused";
  }
  if (doc.draft && exactSource(doc.draft.format, doc.text) !== doc.draft.original) return "Unsaved";
  return "Saved";
}
