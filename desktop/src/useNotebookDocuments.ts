import { computed, ref, shallowReactive, type Ref } from "vue";
import { discardOfferedDraft, draftCheckpoint } from "./draft-recovery";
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
  result?: "comparison" | "stale" | "unknown" | "durability" | "committed" | "invalidated";
}

export interface EditorDocument {
  note: Note | null;
  checkpoint?: ReturnType<typeof draftCheckpoint>;
  discardUnconfirmed?: boolean;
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
    if (![...documents.values()].some(doc => doc.saving || doc.recovering || doc.composing
      || doc.checkpoint?.state.pending
      || ((doc.draft?.result || isDirty(doc) || doc.checkpoint?.touched) && !isRecoverable(doc)))) return false;
    closeBlocked.value = true;
    return true;
  }

  const besideFormat = computed(() => besideDocument.value?.note
    ? editableSource(besideDocument.value.note.content) : null);

  function startEdit(doc: EditorDocument, current: Note, revision: string, format: Draft["format"]) {
    doc.draft = { session: current.session, path: current.path, revision,
      original: current.content, format };
    doc.checkpoint = draftCheckpoint(current);
    doc.history = shallowReactive({ undo: [], redo: [] });
    doc.text = format.text;
    doc.external = null;
    doc.status = "";
  }

  function isRecoverable(doc: EditorDocument) {
    const state = doc.checkpoint?.state;
    return !!state && !state.failed && !state.pending && state.acknowledged === draftSource(doc);
  }

  function checkpointStatus(doc: EditorDocument) {
    if (doc.draft?.result === "comparison") return "";
    if (!doc.draft && doc.note?.recovery?.status === "unavailable") return "Local draft recovery is unavailable.";
    const state = doc.checkpoint?.state;
    if (state?.failed) return "The latest draft could not be confirmed in local recovery storage.";
    if (state?.pending) return "Keeping a local recovery copy…";
    if (doc.draft && !doc.composing && draftSource(doc) === null) {
      return "An incomplete Unicode character prevents a local recovery copy.";
    }
    if (isRecoverable(doc)) return "Local recovery copy is up to date.";
    return "";
  }

  function recordCheckpoint(doc: EditorDocument, text = doc.text) {
    if (!doc.draft || doc.draft.result === "comparison" || doc.composing) return;
    const source = exactSource(doc.draft.format, text);
    if (source !== doc.draft.original || doc.checkpoint?.touched) doc.checkpoint?.checkpoint(source);
  }

  async function restoreDraft(doc: EditorDocument) {
    const shown = doc.note;
    const offered = shown?.recovery;
    if (!shown || offered?.status !== "ready" || !offered.draft || doc.draft || doc.recovering) return;
    doc.recovering = true;
    try {
      const current = await awaitAcknowledgement(readNote(shown.session, shown.path, workspace.nextReadOrder()));
      if (documents.get(shown.path) !== doc || doc.note !== shown) return;
      if (current.session !== shown.session || current.path !== shown.path) throw new Error("Unexpected note");
      doc.note = current;
      const recovery = current.recovery;
      if (recovery?.status !== "ready" || recovery.token !== offered.token || !recovery.draft) {
        doc.status = "The local draft changed or became unavailable. Review the current recovery options.";
        return;
      }
      const { original, source, matchesBase } = recovery.draft;
      const format = editableSource(original);
      if (!format) return;
      startEdit(doc, current, current.revision ?? recovery.revision, format);
      const body = source.slice(format.bom.length);
      doc.text = format.crlf ? body.replaceAll("\r\n", "\n") : body;
      if (!matchesBase || !current.revision) {
        doc.draft = { ...doc.draft!, original, result: "comparison" };
        doc.external = current;
        doc.status = "The original note changed. You can compare or copy the recovered Markdown.";
      }
    } catch (error) {
      if (documents.get(shown.path) !== doc || doc.note !== shown) return;
      if (error === "notebook_changed" || error === "inactive_session") {
        void workspace.invalidateNotebook();
      } else {
        doc.status = "Could not verify the note for draft recovery. Try again.";
      }
    } finally {
      doc.recovering = false;
    }
  }

  async function discardRecovery(doc: EditorDocument) {
    const current = doc.note;
    if (!current || doc.draft || doc.recovering) return;
    doc.recovering = true;
    try {
      const updated = await discardOfferedDraft(current);
      if (documents.get(current.path) === doc && doc.note === current) {
        doc.note = updated;
        doc.status = "Local recovery draft discarded.";
      }
    } catch {
      if (documents.get(current.path) === doc && doc.note === current) {
        doc.status = "Could not confirm discard. The recovery draft is still shown.";
      }
    } finally {
      doc.recovering = false;
    }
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
      writable: () => current() && !doc.saving && !doc.recovering && doc.draft?.result !== "comparison",
      get sketchTarget() { return current() && !doc.draft?.result ? doc.draft ?? undefined : undefined; },
      get text() { return doc.text; },
      get composing() { return doc.composing; },
      get discardUnconfirmed() { return !!doc.discardUnconfirmed; },
      history,
      update(state) {
        const changed = doc.text !== state.text;
        doc.text = state.text;
        doc.selection = state.selection;
        if (changed) recordCheckpoint(doc);
      },
      compose(value, committed) {
        doc.composing = value;
        if (!value && committed !== null) recordCheckpoint(doc, committed);
      },
      async save() { if (current()) await save(doc); },
      async recover() { if (current()) await recover(doc); },
      discard() { if (current()) void discard(doc); },
      closeEditor() {
        const draft = doc.draft;
        if (!current() || !draft || !doc.discardUnconfirmed || doc.saving || doc.recovering || doc.composing) return;
        doc.note = doc.external ?? doc.note;
        finishDiscard(doc, draft, "Editor closed. Local recovery cleanup could not be confirmed.");
      },
    };
  }

  const primaryBinding = computed(() => bindEditor(activeDocument.value, false));
  const besideBinding = computed(() => bindEditor(besideDocument.value, true));

  function finishEdit(doc: EditorDocument, message: string) {
    doc.draft = null;
    doc.checkpoint = undefined;
    doc.discardUnconfirmed = false;
    doc.history = undefined;
    doc.text = "";
    doc.external = null;
    doc.composing = false;
    doc.selection = undefined;
    doc.status = message;
    if (!hasDrafts.value) closeBlocked.value = false;
    workspace.focusAfterEdit(doc);
  }

  async function discard(doc: EditorDocument) {
    const current = doc.draft;
    if (!current || doc.saving || doc.recovering || doc.composing) return;
    const latest = doc.external ?? doc.note;
    if (doc.checkpoint?.touched) {
      doc.recovering = true;
      try {
        if (!latest) throw new Error("Missing draft identity");
        doc.note = await doc.checkpoint.remove(latest);
      } catch {
        doc.discardUnconfirmed = true;
        doc.status = "Could not confirm discard. Copy any edits you need before closing the editor.";
        return;
      } finally {
        doc.recovering = false;
      }
    } else if (doc.external) doc.note = doc.external;
    else if (current.result) doc.note = null;
    finishDiscard(doc, current, "");
  }

  function finishDiscard(doc: EditorDocument, current: Draft, message: string) {
    const invalidated = current.result === "invalidated" || doc.draft?.result === "invalidated";
    finishEdit(doc, message);
    if (invalidated) {
      documents.delete(current.path);
      void workspace.invalidateNotebook();
    } else if (!doc.note) {
      workspace.reopenAfterDiscard(doc, current.path);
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
      if (doc.checkpoint?.state.pending) await doc.checkpoint.settle();
      if (doc.draft !== current) return;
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
    if (outcome === "unchanged" && !doc.checkpoint?.touched) {
      finishEdit(doc, "Unchanged.");
      return;
    }
    if (outcome === "busy" || outcome === "precommit_failure") {
      doc.status = outcome === "busy" ? "Notebook is busy. Try Save again."
        : "Save failed before replacing the file. Try Save again.";
      return;
    }
    const result = outcome === "committed" || outcome === "unchanged" ? "committed"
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
    if (!current?.result || (current.result === "invalidated" || current.result === "comparison") || doc.saving || doc.recovering || doc.composing) return;
    const { session, path, revision, original, submitted, result } = current;
    const warning = result === "durability" ? "Durability is unconfirmed. " : "";
    doc.recovering = true;
    try {
      const latest = await awaitAcknowledgement(readNote(session, path, workspace.nextReadOrder(), revision));
      if (doc.draft !== current) return;
      if (latest.session !== session || latest.path !== path) throw new Error("Unexpected note");
      doc.external = latest;
      if (result !== "stale" && latest.content === submitted && draftSource(doc) === submitted) {
        let message = warning + (result === "committed" ? "Saved." : "The intended content is present on disk.");
        let refreshed = latest;
        if (result === "committed") {
          try {
            refreshed = await doc.checkpoint?.remove(latest) ?? latest;
          } catch {
            message += " Local draft cleanup could not be confirmed.";
          }
        } else if (doc.checkpoint?.touched) {
          message += " The local recovery copy was kept.";
        }
        if (doc.draft !== current) return;
        doc.note = refreshed;
        finishEdit(doc, message);
      } else if ((result === "unknown" || result === "durability") && latest.content === original
        && latest.sameBase && latest.revision) {
        doc.note = latest;
        doc.draft = { ...current, revision: latest.revision, submitted: undefined, result: undefined };
        doc.checkpoint?.rebind(latest);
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
    restoreDraft, discardRecovery, checkpointStatus,
  };
}
