import { invoke } from "@tauri-apps/api/core";
import { computed, onBeforeUnmount, ref, shallowReactive, watch, type Ref } from "vue";
import { discardOfferedDraft, draftCheckpoint } from "./draft-recovery";
import type { EditorBinding, EditorSelection } from "./markdown-edit";
import { publicationPaused, readNote, saveNote, type Note } from "./notebook";
import { editableSource, exactSource } from "./source-edit";
import { useDocumentViews } from "./useDocumentViews";

interface Draft {
  session: string;
  path: string;
  revision: string;
  original: string;
  format: NonNullable<ReturnType<typeof editableSource>>;
  submitted?: string;
  result?: "comparison" | "stale" | "unknown" | "durability" | "committed" | "invalidated" | "external" | "publication";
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
  observed?: { content: string | null };
  recoveryText?: string;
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

  const { viewGeneration, ownsView, checkExternal, offerRequests } = useDocumentViews(
    activeDocument, besideDocument, findDocument, awaitAcknowledgement, workspace.invalidateNotebook,
  );

  function findDocument(path: string) { return documents.get(path); }
  function removeDocument(path: string) {
    documents.get(path)?.checkpoint?.retire();
    documents.delete(path);
  }

  function resetDocuments() {
    for (const doc of documents.values()) doc.checkpoint?.retire();
    documents.clear();
  }
  onBeforeUnmount(resetDocuments);

  function ownsDraft(doc: EditorDocument, current: Draft) {
    return documents.get(current.path) === doc && doc.draft === current;
  }

  function invalidateDocuments() {
    for (const [path, doc] of documents) {
      doc.checkpoint?.retire();
      if (!doc.draft) {
        documents.delete(path);
        continue;
      }
      doc.external = null;
      doc.observed = undefined;
      doc.draft = { ...doc.draft, result: "invalidated" };
      doc.status = "Notebook unavailable. You can copy your draft.";
    }
  }

  const editorFormat = computed(() => note.value ? editableSource(note.value.content) : null);

  function draftSource(doc: EditorDocument) {
    return doc.recoveryText ?? (doc.draft ? exactSource(doc.draft.format, doc.text) : null);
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
    if (current.result === "publication" || publicationPaused(doc.external ?? doc.note) || doc.discardUnconfirmed) {
      return "Copy any draft text you want to keep, then use Abandon local draft before closing.";
    }
    if (current.result) return "Reread the original note or discard your draft before closing.";
    if (doc.checkpoint?.state.pending) return "Wait for the local recovery copy to be confirmed before closing.";
    if (doc === besideDocument.value ? besideCheckpointRetry.value
      : doc === activeDocument.value && primaryCheckpointRetry.value) {
      return "Retry the local draft, save, or discard your changes before closing.";
    }
    return "Finish saving or discard your draft before closing.";
  }

  const closePending = ref(false);
  const closeError = ref("");
  const canCancelClose = ref(false);
  let closeAttempt = 0;

  async function cancelClose() {
    canCancelClose.value = false;
    closeError.value = "Checking whether the window can stay open…";
    try {
      const cancelled = await awaitAcknowledgement(invoke<boolean>("cancel_draft_close", { attempt: closeAttempt }));
      if (cancelled === true) {
        closePending.value = false;
        closeError.value = "The window could not close safely. Your edits are still open.";
      } else if (cancelled === false) {
        closeError.value = "The window is closing.";
      } else {
        throw new Error("Missing close cancellation acknowledgement");
      }
    } catch {
      closeError.value = "Could not confirm that closing was cancelled. Editing is paused.";
      canCancelClose.value = true;
    }
  }

  const needsCheckpoint = (doc: EditorDocument) => doc.draft?.result || isDirty(doc) || doc.checkpoint?.touched;
  const busy = (doc: EditorDocument) => doc.saving || doc.recovering || doc.composing || doc.checkpoint?.state.pending;

  const hasCloseBlockers = computed(() => [...documents.values()].some(doc => busy(doc)
    || (needsCheckpoint(doc) && !doc.checkpoint?.closeCheckpoint(draftSource(doc)))));
  const closeWasBlocked = ref(false);
  const closeBlocked = computed(() => closeWasBlocked.value && hasCloseBlockers.value);
  watch(hasCloseBlockers, blocked => {
    if (!blocked) closeWasBlocked.value = false;
  });

  function protectClose() {
    const blocked = hasCloseBlockers.value;
    if (blocked) closeWasBlocked.value = true;
    return blocked;
  }

  async function requestClose() {
    if (closePending.value) return;
    if (protectClose()) return;
    const checkpoints = [...documents.values()].filter(needsCheckpoint)
      .map(doc => doc.checkpoint?.closeCheckpoint(draftSource(doc)));
    closePending.value = true;
    closeError.value = "";
    const attempt = ++closeAttempt;
    try {
      await awaitAcknowledgement(invoke("close_with_drafts", { attempt, checkpoints }));
    } catch {
      await cancelClose();
    }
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
    doc.observed = undefined;
    doc.recoveryText = undefined;
    doc.status = "";
  }

  function checkpointStatus(doc: EditorDocument) {
    if (doc.draft?.result === "comparison") return "";
    if (!doc.draft && doc.note?.recovery?.status === "unavailable") return "Local draft recovery is unavailable.";
    const state = doc.checkpoint?.state;
    if (state?.pending) return "Saving local recovery copy…";
    if (doc.checkpoint?.closeCheckpoint(draftSource(doc))) return "Local recovery copy is up to date.";
    if (state?.failure === "busy" && state.writeRevision !== undefined) {
      return "Local recovery storage is busy. Your latest edits are still open.";
    }
    if (state && (state.failure || (doc.note?.recovery && state.writeRevision === undefined))) {
      return "Could not confirm the local recovery copy. Keep the editor open or copy your edits.";
    }
    if (doc.draft && !doc.composing && draftSource(doc) === null) {
      return "An incomplete Unicode character prevents a local recovery copy.";
    }
    return "";
  }

  function checkpointRetry(doc: EditorDocument | undefined, beside: boolean) {
    const current = doc?.draft;
    const checkpoint = doc?.checkpoint;
    if (!doc || !current || !checkpoint) return;
    // A rendered action belongs to this pane and draft, even after navigation.
    const view = viewGeneration(doc);
    const pane = beside ? besideDocument : activeDocument;
    const allowed = (source: string | null) => pane.value === doc && ownsView(doc, current.path, view)
      && ownsDraft(doc, current) && doc.checkpoint === checkpoint && !current.result
      && doc.note?.session === current.session && doc.note.path === current.path
      && doc.note.revision === current.revision && !doc.external && !doc.observed && !doc.discardUnconfirmed
      && !publicationPaused(doc.note) && !busy(doc) && !closePending.value
      && checkpoint.canRetry(source, current.revision);
    if (!allowed(draftSource(doc))) return;
    return () => {
      const source = draftSource(doc);
      if (allowed(source)) checkpoint.checkpoint(source);
    };
  }

  const primaryCheckpointRetry = computed(() => checkpointRetry(activeDocument.value, false));
  const besideCheckpointRetry = computed(() => checkpointRetry(besideDocument.value, true));

  function recordCheckpoint(doc: EditorDocument, text = doc.text) {
    if (!doc.draft || doc.draft.result === "comparison" || doc.draft.result === "external"
      || doc.draft.result === "publication" || doc.draft.result === "invalidated" || doc.composing) return;
    const source = exactSource(doc.draft.format, text);
    if (source !== doc.draft.original || doc.checkpoint?.touched) doc.checkpoint?.checkpoint(source);
  }

  function retireRecoveryOffers() {
    for (const doc of documents.values()) {
      if (offerRequests.delete(doc)) doc.recovering = false;
    }
  }

  async function restoreDraft(doc: EditorDocument) {
    const shown = doc.note;
    const offered = shown?.recovery;
    if (!shown || offered?.status !== "ready" || !offered.draft || doc.draft || doc.recovering) return;
    const view = viewGeneration(doc);
    const request = Symbol();
    offerRequests.set(doc, request);
    const isCurrent = () => offerRequests.get(doc) === request && ownsView(doc, shown.path, view) && doc.note === shown;
    doc.recovering = true;
    try {
      const current = await awaitAcknowledgement(readNote(shown.session, shown.path, workspace.nextReadOrder()));
      if (!isCurrent()) return;
      if (current.session !== shown.session || current.path !== shown.path) throw new Error("Unexpected note");
      const recovery = current.recovery;
      if (recovery?.status !== "ready" || recovery.token !== offered.token || !recovery.draft) {
        doc.note = current;
        doc.status = "The local draft changed or became unavailable. Review the current recovery options.";
        return;
      }
      const { original, source, matchesBase } = recovery.draft;
      const format = editableSource(original);
      const recovered = editableSource(source);
      if (!format || !recovered) return;
      doc.note = current;
      startEdit(doc, current, current.revision ?? recovery.revision, format);
      doc.text = recovered.text;
      if (!matchesBase || !current.revision || exactSource(format, doc.text) !== source) {
        doc.recoveryText = source;
        doc.draft = { ...doc.draft!, original, result: "comparison" };
        doc.external = current;
        doc.status = "The original note changed. You can compare or copy the recovered Markdown.";
      }
    } catch (error) {
      if (!isCurrent()) return;
      if (error === "notebook_changed" || error === "inactive_session") {
        void workspace.invalidateNotebook();
      } else {
        doc.status = "Could not verify the note for draft recovery. Try again.";
      }
    } finally {
      if (offerRequests.get(doc) === request) {
        offerRequests.delete(doc);
        doc.recovering = false;
      }
    }
  }

  async function discardRecovery(doc: EditorDocument) {
    const current = doc.note;
    if (!current || doc.draft || doc.recovering) return;
    const view = viewGeneration(doc);
    const request = Symbol();
    offerRequests.set(doc, request);
    const isCurrent = () => offerRequests.get(doc) === request && ownsView(doc, current.path, view) && doc.note === current;
    doc.recovering = true;
    try {
      const updated = await discardOfferedDraft(current, isCurrent);
      if (isCurrent()) {
        doc.note = updated;
        doc.status = "Local recovery draft discarded.";
      }
    } catch {
      if (isCurrent()) {
        doc.status = "Could not confirm discard. The recovery draft is still shown.";
      }
    } finally {
      if (offerRequests.get(doc) === request) {
        offerRequests.delete(doc);
        doc.recovering = false;
      }
    }
  }

  // A binding belongs to a particular draft and pane. Save recovery can replace
  // the revision metadata without changing the identity of the draft history.
  function bindEditor(doc: EditorDocument | undefined, beside: boolean): EditorBinding | undefined {
    const history = doc?.history;
    if (!doc || !history) return;
    const key = Symbol();
    const view = viewGeneration(doc);
    const current = () => doc.history === history
      && (beside ? besideDocument.value : activeDocument.value) === doc;
    const sourceWritable = () => current() && !doc.saving && !doc.recovering && doc.draft?.result !== "comparison" && doc.draft?.result !== "external"
      && doc.draft?.result !== "publication";
    return {
      key,
      current,
      writable: () => !closePending.value && sourceWritable(),
      get sketchTarget() {
        return sourceWritable() && !doc.composing && !doc.draft?.result ? doc.draft ?? undefined : undefined;
      },
      get text() { return doc.text; },
      get composing() { return doc.composing; },
      get publicationPaused() { return doc.draft?.result === "publication" || publicationPaused(doc.external ?? doc.note); },
      get abandonBlocked() { return !!busy(doc) || closePending.value; },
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
      async recover() {
        if (!current() || closePending.value) return;
        if (doc.draft?.result === "external") await checkExternal(doc, true);
        else await recover(doc, () => current() && ownsView(doc, doc.note?.path ?? "", view));
      },
      discard() { if (current() && !closePending.value) void discard(doc); },
      abandon() { if (current() && !closePending.value) void abandonLocalDraft(doc); },
    };
  }

  const primaryBinding = computed(() => bindEditor(activeDocument.value, false));
  const besideBinding = computed(() => bindEditor(besideDocument.value, true));

  function finishEdit(doc: EditorDocument, message: string) {
    doc.checkpoint?.retire();
    doc.draft = null;
    doc.checkpoint = undefined;
    doc.discardUnconfirmed = false;
    doc.history = undefined;
    doc.text = "";
    doc.external = null;
    doc.observed = undefined;
    doc.recoveryText = undefined;
    doc.composing = false;
    doc.selection = undefined;
    doc.status = message;
    workspace.focusAfterEdit(doc);
  }

  async function discard(doc: EditorDocument) {
    const current = doc.draft;
    if (!current || !ownsDraft(doc, current) || doc.saving || doc.recovering || doc.composing) return;
    if (current.result === "invalidated") {
      // Dismiss the renderer copy while preserving any native recovery record.
      finishDiscard(doc, current, "");
      return;
    }
    let latest = doc.external ?? doc.note;
    if (current.result === "publication" || publicationPaused(latest)) return;
    if (doc.checkpoint?.touched) {
      doc.recovering = true;
      try {
        // Save may have consumed the browser snapshot even when its reply
        // was lost. Reread for authorization, keeping our checkpoint token.
        if (doc.discardUnconfirmed || (current.result && !doc.external)) {
          latest = await rereadForDiscard(current);
          if (!ownsDraft(doc, current)) return;
        }
        if (!latest || publicationPaused(latest)) throw new Error("Missing draft identity");
        const updated = await doc.checkpoint.remove(latest);
        if (!ownsDraft(doc, current)) return;
        doc.note = updated;
      } catch {
        if (!ownsDraft(doc, current)) return;
        doc.discardUnconfirmed = true;
        doc.status = "Could not confirm discard. Copy any edits you need before abandoning the local draft.";
        return;
      } finally {
        doc.recovering = false;
      }
    } else if (doc.external) doc.note = doc.external;
    else if (current.result) doc.note = null;
    finishDiscard(doc, current, "");
  }

  async function rereadForDiscard(current: Draft) {
    if (current.result === "invalidated") throw new Error("Notebook unavailable");
    const latest = await awaitAcknowledgement(readNote(current.session, current.path, workspace.nextReadOrder()));
    if (latest.session !== current.session || latest.path !== current.path) throw new Error("Unexpected note");
    return latest;
  }

  async function abandonLocalDraft(doc: EditorDocument) {
    const current = doc.draft;
    if (!current || !ownsDraft(doc, current) || busy(doc)
      || !(doc.discardUnconfirmed || current.result === "publication" || publicationPaused(doc.external ?? doc.note))) return;
    // Explicitly abandon the open copy. A read can refresh the recovery offer,
    // but this action never requests removal of any native draft or history.
    doc.recovering = true;
    try {
      const latest = await rereadForDiscard(current).catch(() => null);
      if (!ownsDraft(doc, current)) return;
      doc.note = latest;
      finishDiscard(doc, current, "Open draft abandoned.");
    } finally {
      doc.recovering = false;
    }
  }

  function finishDiscard(doc: EditorDocument, current: Draft, message: string) {
    const invalidated = current.result === "invalidated" || doc.draft?.result === "invalidated";
    finishEdit(doc, message);
    if (invalidated) {
      removeDocument(current.path);
      void workspace.invalidateNotebook();
    } else if (!doc.note) {
      workspace.reopenAfterDiscard(doc, current.path);
    }
  }

  async function save(doc: EditorDocument) {
    const current = doc.draft;
    if (closePending.value || !current || !ownsDraft(doc, current) || current.result
      || publicationPaused(doc.note)
      || doc.saving || doc.recovering || doc.composing) return;
    const submitted = draftSource(doc);
    if (submitted === null) {
      doc.status = "The draft contains an incomplete Unicode character. Correct it before saving.";
      return;
    }
    const { session, path, revision } = current;
    doc.saving = true;
    doc.status = "";
    let outcome;
    try {
      if (doc.checkpoint?.state.pending) await doc.checkpoint.settle();
      if (!ownsDraft(doc, current)) return;
      const reply = await awaitAcknowledgement(saveNote({ session, path, revision, source: submitted }));
      if (reply.session === session && reply.path === path && reply.revision === revision) {
        outcome = reply.outcome;
      }
    } catch {
      // A lost acknowledgement does not establish whether rename occurred.
    } finally {
      doc.saving = false;
    }
    if (!ownsDraft(doc, current)) return;
    if (outcome === "publication_paused") {
      doc.draft = { ...current, result: "publication" };
      doc.status = "Saving is paused to protect publication recovery. Your local draft is still open.";
      return;
    }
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
      : result === "committed" ? "Confirming saved Markdown…"
      : "The save outcome is unknown. Reread the original note before retrying.";
    if (result === "committed") await recover(doc);
  }

  async function recover(doc: EditorDocument, viewCurrent = () => true) {
    const current = doc.draft;
    if (!current?.result || !ownsDraft(doc, current) || current.result === "invalidated"
      || current.result === "external" || doc.saving || doc.recovering || doc.composing) return;
    const { session, path, revision, original, submitted, result } = current;
    const view = viewGeneration(doc);
    doc.external = null;
    const warning = result === "durability" ? "Durability is unconfirmed. " : "";
    doc.recovering = true;
    try {
      const latest = await awaitAcknowledgement(readNote(session, path, workspace.nextReadOrder(), revision));
      if (!ownsDraft(doc, current)) return;
      if (latest.session !== session || latest.path !== path) throw new Error("Unexpected note");
      // An ordered read can replace the native revision after its pane retires.
      // Refresh only the retained draft's checkpoint authorization in that case.
      doc.checkpoint?.revalidate(latest);
      if (!viewCurrent()) return;
      if (ownsView(doc, path, view)) doc.external = latest;
      if (result === "comparison") {
        doc.status = "Review the current on-disk source alongside your draft.";
        return;
      }
      if (result === "publication" && latest.recovery && !publicationPaused(latest)
        && (!latest.recovery.operations?.length || draftSource(doc) === original)
        && latest.sameBase && latest.revision && latest.content === original) {
        doc.note = latest;
        doc.draft = { ...current, revision: latest.revision, result: undefined };
        doc.external = null;
        doc.status = "Publication safety was verified. You can retry Save.";
        return;
      }
      if (publicationPaused(latest) || result === "publication") {
        doc.status = "Saving is paused. Your local draft and recovery evidence have been kept.";
        return;
      }
      const checkpoint = doc.checkpoint;
      if (result !== "stale" && latest.content === submitted && draftSource(doc) === submitted) {
        let message = warning + (result === "committed" ? "Saved." : "The intended content is present on disk.");
        let refreshed = latest;
        // A pending worker could change the token before remove uses it.
        // With no acknowledgement, keep the initial absence-token fence.
        if (result === "committed" && !checkpoint?.state.pending
          && (checkpoint?.state.acknowledged === undefined || checkpoint.closeCheckpoint(latest.content))) {
          try {
            refreshed = await checkpoint?.remove(latest) ?? latest;
          } catch {
            message += " Local draft cleanup could not be confirmed.";
          }
        } else if (checkpoint?.touched) {
          message += " The local recovery copy was kept.";
        }
        if (!ownsDraft(doc, current) || !viewCurrent()) return;
        doc.note = refreshed;
        finishEdit(doc, message);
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
      if (!ownsDraft(doc, current)) return;
      doc.checkpoint?.revalidate();
      if (!viewCurrent()) return;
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
    closeBlocked, closePending, closeError, canCancelClose, cancelClose, closeHint, protectClose, requestClose, editorFormat, besideFormat, noteSwitchHint,
    startEdit, primaryBinding, besideBinding, save, draftSource, isDirty, source, dirty,
    restoreDraft, discardRecovery, retireRecoveryOffers, checkpointStatus, primaryCheckpointRetry, besideCheckpointRetry, checkExternal,
  };
}
