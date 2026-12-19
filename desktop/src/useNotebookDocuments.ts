import { computed, ref, shallowReactive, type Ref } from "vue";
import type { EditorBinding, EditorSelection } from "./markdown-edit";
import { readNote, saveNote, type Note } from "./notebook";
import { editableSource, exactSource } from "./source-edit";

interface Draft {
  session: string;
  path: string;
  revision: string;
  original: string;
  format: NonNullable<ReturnType<typeof editableSource>>;
  submitted?: string;
  result?: "stale" | "unknown" | "durability" | "committed" | "invalidated";
}

export interface EditorDocument {
  note: Note | null;
  draft: Draft | null;
  text: string;
  composing: boolean;
  saving: boolean;
  recovering: boolean;
  external: Note | null;
  status: string;
  selection?: EditorSelection;
  history?: EditorBinding["history"];
}

interface DocumentWorkspace {
  nextReadOrder: () => number;
  invalidateNotebook: () => Promise<void>;
  focusAfterEdit: (doc: EditorDocument) => void;
  reopenAfterDiscard: (doc: EditorDocument, path: string) => void;
}

const acknowledgementTimeoutMs = 10_000;

async function awaitAcknowledgement<T>(request: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([request, new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject(new Error("Notebook acknowledgement timed out")), acknowledgementTimeoutMs);
    })]);
  } finally {
    clearTimeout(timer);
  }
}

export function useNotebookDocuments(
  selectedPath: Ref<string | null>,
  besidePath: Ref<string | null>,
  workspace: DocumentWorkspace,
) {
  const documents = shallowReactive(new Map<string, EditorDocument>());

  function documentFor(path: string) {
    let current = documents.get(path);
    if (!current) {
      current = shallowReactive<EditorDocument>({
        note: null, draft: null, text: "", composing: false, saving: false,
        recovering: false, external: null, status: "",
      });
      documents.set(path, current);
    }
    return current;
  }

  const activeDocument = computed(() => selectedPath.value === null
    ? undefined : documents.get(selectedPath.value));
  const note = computed(() => activeDocument.value?.note ?? null);
  const draft = computed(() => activeDocument.value?.draft ?? null);
  const composing = computed(() => activeDocument.value?.composing ?? false);
  const external = computed(() => activeDocument.value?.external ?? null);
  const saveStatus = computed(() => activeDocument.value?.status ?? "");
  const hasDrafts = computed(() => [...documents.values()].some(doc => doc.draft));
  const besideDocument = computed(() => besidePath.value === null ? undefined : documents.get(besidePath.value));

  function findDocument(path: string) { return documents.get(path); }
  function removeDocument(path: string) { documents.delete(path); }
  function resetDocuments() { documents.clear(); }

  function invalidateDocuments() {
    for (const [path, doc] of documents) {
      if (!doc.draft) {
        documents.delete(path);
        continue;
      }
      doc.external = null;
      doc.draft = { ...doc.draft, result: "invalidated" };
      doc.status = "Notebook unavailable. You can copy your draft.";
    }
  }

  const closeBlocked = ref(false);
  const editorFormat = computed(() => note.value ? editableSource(note.value.content) : null);

  function draftSource(doc: EditorDocument) {
    return doc.draft ? exactSource(doc.draft.format, doc.text) : null;
  }

  function isDirty(doc: EditorDocument) {
    return doc.draft !== null && draftSource(doc) !== doc.draft.original;
  }

  const source = computed(() => activeDocument.value ? draftSource(activeDocument.value) : null);
  const dirty = computed(() => !!activeDocument.value && isDirty(activeDocument.value));
  const noteSwitchHint = computed(() => {
    if (draft.value?.result) return "Your draft stays open. Review the save status before retrying.";
    if (composing.value) return "Finish composition before switching notes.";
    if (!dirty.value) return "You can switch notes and return to this draft.";
    return "Your draft stays open when you switch notes.";
  });

  function closeHint(doc: EditorDocument | undefined) {
    const current = doc?.draft;
    if (!current) return "Switch to a tab with a draft to finish editing before closing.";
    if (current.result === "invalidated") return "Copy any draft text you want to keep, then discard your draft before closing.";
    if (current.result) return "Reread the original note or discard your draft before closing.";
    return "Finish saving or discard your draft before closing.";
  }

  function protectClose() {
    if (![...documents.values()].some(doc => doc.draft?.result || isDirty(doc)
      || doc.saving || doc.recovering || doc.composing)) return false;
    closeBlocked.value = true;
    return true;
  }

  const besideFormat = computed(() => besideDocument.value?.note
    ? editableSource(besideDocument.value.note.content) : null);

  function startEdit(doc: EditorDocument, current: Note, revision: string, format: Draft["format"]) {
    doc.draft = { session: current.session, path: current.path, revision,
      original: current.content, format };
    doc.history = shallowReactive({ undo: [], redo: [] });
    doc.text = format.text;
    doc.external = null;
    doc.status = "";
  }

  // A binding belongs to a particular draft and pane. Save recovery can replace
  // the revision metadata without changing the identity of the draft history.
  function bindEditor(doc: EditorDocument | undefined, beside: boolean): EditorBinding | undefined {
    const history = doc?.history;
    if (!doc || !history) return;
    const key = Symbol();
    const current = () => doc.history === history
      && (beside ? besideDocument.value : activeDocument.value) === doc;
    return {
      key,
      current,
      writable: () => current() && !doc.saving && !doc.recovering,
      get text() { return doc.text; },
      get composing() { return doc.composing; },
      history,
      update(state) {
        doc.text = state.text;
        doc.selection = state.selection;
      },
      compose(value) { doc.composing = value; },
      async save() { if (current()) await save(doc); },
      async recover() { if (current()) await recover(doc); },
      discard() { if (current()) discard(doc); },
    };
  }

  const primaryBinding = computed(() => bindEditor(activeDocument.value, false));
  const besideBinding = computed(() => bindEditor(besideDocument.value, true));

  function finishEdit(doc: EditorDocument, message: string) {
    doc.draft = null;
    doc.history = undefined;
    doc.text = "";
    doc.external = null;
    doc.composing = false;
    doc.selection = undefined;
    doc.status = message;
    if (!hasDrafts.value) closeBlocked.value = false;
    workspace.focusAfterEdit(doc);
  }

  function discard(doc: EditorDocument) {
    if (!doc.draft || doc.saving || doc.recovering || doc.composing) return;
    const path = doc.draft.path;
    const unavailable = doc.draft.result === "invalidated";
    if (doc.external) doc.note = doc.external;
    else if (doc.draft.result) doc.note = null;
    finishEdit(doc, "");
    if (unavailable) {
      documents.delete(path);
      void workspace.invalidateNotebook();
    } else if (!doc.note) {
      workspace.reopenAfterDiscard(doc, path);
    }
  }

  async function save(doc: EditorDocument) {
    const current = doc.draft;
    if (!current || current.result || doc.saving || doc.recovering || doc.composing) return;
    const submitted = draftSource(doc);
    if (submitted === null) {
      doc.status = "The draft contains an incomplete Unicode character. Correct it before saving.";
      return;
    }
    const { session, path, revision } = current;
    doc.saving = true;
    doc.status = "Saving…";
    let outcome;
    try {
      const reply = await awaitAcknowledgement(saveNote({ session, path, revision, source: submitted }));
      if (reply.session === session && reply.path === path && reply.revision === revision) {
        outcome = reply.outcome;
      }
    } catch {
      // A lost acknowledgement does not establish whether rename occurred.
    } finally {
      doc.saving = false;
    }
    if (doc.draft !== current) return;
    if (outcome === "unchanged") {
      finishEdit(doc, "Unchanged.");
      return;
    }
    if (outcome === "busy" || outcome === "precommit_failure") {
      doc.status = outcome === "busy" ? "Notebook is busy. Try Save again."
        : "Save failed before replacing the file. Try Save again.";
      return;
    }
    const result = outcome === "committed" ? "committed"
      : outcome === "committed_durability_unconfirmed" ? "durability"
      : outcome === "invalidated" ? "invalidated"
      : outcome === "stale" ? "stale" : "unknown";
    doc.draft = { ...current, submitted, result };
    if (result === "invalidated") void workspace.invalidateNotebook();
    doc.status = result === "durability" ? "Replacement occurred. Durability is unconfirmed. Reread the file."
      : result === "invalidated" ? "Notebook unavailable. You can copy your draft."
      : result === "stale" ? "The original note changed. Reread it to compare with your draft."
      : result === "committed" ? "Saved. Refreshing the note…"
      : "The save outcome is unknown. Reread the original note before retrying.";
    if (result === "committed") await recover(doc);
  }

  async function recover(doc: EditorDocument) {
    const current = doc.draft;
    if (!current?.result || current.result === "invalidated" || doc.saving || doc.recovering || doc.composing) return;
    const { session, path, revision, original, submitted, result } = current;
    const warning = result === "durability" ? "Durability is unconfirmed. " : "";
    doc.recovering = true;
    try {
      const latest = await awaitAcknowledgement(readNote(session, path, workspace.nextReadOrder(), revision));
      if (doc.draft !== current) return;
      if (latest.session !== session || latest.path !== path) throw new Error("Unexpected note");
      doc.external = latest;
      if (result !== "stale" && latest.content === submitted && draftSource(doc) === submitted) {
        doc.note = latest;
        finishEdit(doc, warning + (result === "committed" ? "Saved." : "The intended content is present on disk."));
      } else if ((result === "unknown" || result === "durability") && latest.content === original
        && latest.sameBase && latest.revision) {
        doc.note = latest;
        doc.draft = { ...current, revision: latest.revision, submitted: undefined, result: undefined };
        doc.external = null;
        doc.status = warning + "The original note is still present. You can retry Save.";
      } else {
        doc.status = warning + "Review the current on-disk source alongside your draft.";
      }
    } catch (error) {
      if (doc.draft !== current) return;
      if (error === "notebook_changed" || error === "inactive_session") {
        doc.draft = { ...current, result: "invalidated" };
        void workspace.invalidateNotebook();
        doc.status = warning + "Notebook unavailable. You can copy your draft.";
        return;
      }
      doc.external = null;
      doc.status = warning + (error === "picker_busy" ? "Notebook is busy. Reread again when it is ready."
        : result === "committed" ? "Saved, but the note could not be refreshed."
        : "Could not reread the original note. Your draft is still available.");
    } finally {
      doc.recovering = false;
    }
  }

  return {
    documentFor, findDocument, removeDocument, resetDocuments, invalidateDocuments,
    activeDocument, besideDocument, note, draft, composing, external, saveStatus, hasDrafts,
    closeBlocked, closeHint, protectClose, editorFormat, besideFormat, noteSwitchHint,
    startEdit, primaryBinding, besideBinding, save, draftSource, isDirty, source, dirty,
  };
}
