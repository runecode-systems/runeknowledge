<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, shallowReactive, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import DraftEditor from "./DraftEditor.vue";
import NoteReader from "./NoteReader.vue";
import { notebookFolders, pathGroups } from "./reader";
import { noteBacklinks, type Backlinks, chooseNotebook, readNote, saveNote, searchNotebook, showSource, type Note, type Notebook, type SearchResults } from "./notebook";

import type { EditorBinding, EditorSelection } from "./markdown-edit";
import { editableSource, exactSource } from "./source-edit";

const props = defineProps<{ closeGuardUnavailable?: boolean }>();
const notebook = shallowRef<Notebook | null>(null);
const tabs = ref<string[]>([]);
const besidePath = ref<string | null>(null);
const focusedPane = ref<"primary" | "beside" | null>("primary");
const besideReading = ref(false);
const besideError = ref(false);
let besideRequest = 0;

function rememberTab(path: string) {
  if (!tabs.value.includes(path)) tabs.value.push(path);
}

async function closeTab(path: string) {
  if (choosing.value || composing.value || documents.get(path)?.draft) return;
  const index = tabs.value.indexOf(path);
  tabs.value = tabs.value.filter(tab => tab !== path);
  if (besidePath.value === path) closeSplit(false);
  documents.delete(path);
  const next = tabs.value[Math.min(index, tabs.value.length - 1)];
  if (selectedPath.value === path) {
    if (next === undefined) clearNote();
    else {
      if (next === besidePath.value) clearNote();
      void open(next);
    }
  }
  await nextTick();
  const buttons = reader.value?.querySelectorAll<HTMLButtonElement>(".open-note > button:first-child");
  (buttons?.[Math.min(index, tabs.value.length - 1)] ?? reader.value)?.focus({ preventScroll: true });
}

async function closeSplit(restoreFocus = true) {
  const doc = besideDocument.value;
  if (doc?.composing) return;
  if (doc) rememberSelection(doc, besideEditor.value?.field);
  const path = besidePath.value;
  resetBeside();
  if (!restoreFocus) return;
  await nextTick();
  if (besidePath.value !== null) return;
  const buttons = reader.value?.querySelectorAll<HTMLButtonElement>(".open-note > button:first-child");
  (buttons?.[tabs.value.indexOf(path ?? "")] ?? reader.value)?.focus();
}

function resetBeside() {
  ++besideRequest;
  besidePath.value = null;
  besideReading.value = false;
  besideError.value = false;
  if (focusedPane.value === "beside") focusedPane.value = "primary";
}

function clearTabs() {
  tabs.value = [];
  documents.clear();
  invalidated.value = false;
  resetBeside();
}
const choosing = ref(false);
const selectedPath = ref<string | null>(null);
const reading = ref(false);
const notebookError = ref<"open" | "unavailable" | null>(null);
const noteError = ref("");
const mode = ref<"read" | "source">("read");
const openButton = ref<HTMLButtonElement | null>(null);
const notesNav = ref<HTMLElement | null>(null);
const reader = ref<HTMLElement | null>(null);
const folderPath = ref<string | null>(null);
const locationHeading = ref<HTMLElement | null>(null);
const groups = computed(() => pathGroups(notebook.value?.paths ?? []));
const folders = computed(() => notebookFolders(notebook.value?.paths ?? []));
const folder = computed(() => folderPath.value === null ? undefined : folders.value.get(folderPath.value));
const visibleGroups = computed(() => folder.value
  ? [{ parent: folderPath.value, notes: folder.value.notes }]
  : groups.value);
const breadcrumbs = computed(() => selectedPath.value?.split("/") ?? []);

const keyboardFocus = ref(false);
const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
function usePointerFocus() { keyboardFocus.value = false; }
function useKeyboardFocus(event: KeyboardEvent) {
  if (event.defaultPrevented) return;
  const doc = focusedPane.value === "beside" ? besideDocument.value
    : focusedPane.value === "primary" ? activeDocument.value : undefined;
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (doc?.draft && event.key.toLowerCase() === "s" && modifier
    && !event.altKey && !event.shiftKey) {
    if (event.isComposing || event.keyCode === 229 || doc.composing) return;
    event.preventDefault();
    if (!event.repeat) void save(doc);
    return;
  }
  if (event.key === "Tab" && !event.altKey && !event.ctrlKey && !event.metaKey) {
    keyboardFocus.value = true;
  }
}

const notebookLayout = ref<HTMLElement | null>(null);
const stacked = ref(false);
const sidebarWidth = ref<number | null>(null);
const sidebarMin = ref(176);
const sidebarMax = ref(176);
const sidebarDefault = ref(176);
const sidebarCurrent = computed(() => sidebarWidth.value ?? sidebarDefault.value);
let drag: { handle: HTMLElement; pointer: number; x: number; width: number } | null = null;

function resizeSidebar(width: number) {
  sidebarWidth.value = Math.max(sidebarMin.value, Math.min(sidebarMax.value, Math.round(width)));
}

function stopSidebarDrag(event?: PointerEvent) {
  if (!drag || (event && event.pointerId !== drag.pointer)) return;
  const { handle, pointer } = drag;
  drag = null;
  if (handle.hasPointerCapture(pointer)) handle.releasePointerCapture(pointer);
}

function measureSidebar() {
  const layout = notebookLayout.value;
  stacked.value = window.matchMedia("(max-width: 36rem)").matches;
  if (!layout || stacked.value) {
    stopSidebarDrag();
    return;
  }
  const rem = parseFloat(window.getComputedStyle(layout.ownerDocument.documentElement).fontSize);
  const available = layout.clientWidth;
  sidebarMin.value = Math.ceil(11 * rem);
  sidebarMax.value = Math.max(sidebarMin.value, Math.floor(available - 20 * rem));
  sidebarDefault.value = Math.max(sidebarMin.value, Math.round(available * .27));
  if (sidebarWidth.value !== null) resizeSidebar(sidebarWidth.value);
}

watch(notebookLayout, () => {
  stopSidebarDrag();
  measureSidebar();
}, { flush: "post" });

function startSidebarDrag(event: PointerEvent) {
  if (stacked.value || drag || !event.isPrimary || event.button !== 0) return;
  const handle = event.currentTarget as HTMLElement;
  handle.setPointerCapture(event.pointerId);
  drag = { handle, pointer: event.pointerId, x: event.clientX, width: sidebarCurrent.value };
}

function moveSidebarDrag(event: PointerEvent) {
  if (stacked.value || !drag || event.pointerId !== drag.pointer) return;
  resizeSidebar(drag.width + event.clientX - drag.x);
}

function resizeSidebarWithKey(event: KeyboardEvent) {
  if (stacked.value || drag) return;
  const step = sidebarMin.value / 11;
  let width: number;
  switch (event.key) {
    case "ArrowLeft": width = sidebarCurrent.value - step; break;
    case "ArrowRight": width = sidebarCurrent.value + step; break;
    case "Home": width = sidebarMin.value; break;
    case "End": width = sidebarMax.value; break;
    default: return;
  }
  event.preventDefault();
  keyboardFocus.value = true;
  resizeSidebar(width);
}

interface Draft {
  session: string;
  path: string;
  revision: string;
  original: string;
  format: NonNullable<ReturnType<typeof editableSource>>;
  submitted?: string;
  result?: "stale" | "unknown" | "durability" | "committed" | "invalidated";
}

interface EditorDocument {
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

const documents = shallowReactive(new Map<string, EditorDocument>());
const invalidated = ref(false);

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
const primaryEditor = ref<InstanceType<typeof DraftEditor> | null>(null);
const besideEditor = ref<InstanceType<typeof DraftEditor> | null>(null);
const menuReady = ref(false);
let menuDisposed = false;
let unlistenMenu: UnlistenFn | undefined;
let menuGeneration = 0;
let deliveredGeneration = 0;
const menuTarget = computed(() => {
  const editor = primaryEditor.value?.menuHistory ? primaryEditor.value : besideEditor.value;
  const history = editor?.menuHistory;
  return history ? { editor, history } : null;
});

function publishHistoryMenu(history: { undo: boolean; redo: boolean } | null) {
  void invoke("set_markdown_history_menu", { generation: ++menuGeneration, history })
    .catch(error => console.error("Could not update the macOS Edit menu", error));
}

// Synchronous invalidation also covers a blur/refocus or a blocked/unblocked
// transition within the same Vue render tick.
watch(() => menuReady.value ? menuTarget.value : undefined, (target, previous) => {
  if (target === undefined || (target === null && previous === undefined)) return;
  publishHistoryMenu(target ? { undo: !!target.history.undo, redo: !!target.history.redo } : null);
}, { flush: "sync" });
const besidePane = ref<HTMLElement | null>(null);
const besideEditButton = ref<HTMLButtonElement | null>(null);
const editor = computed(() => primaryEditor.value?.field);
const besideDocument = computed(() => besidePath.value === null ? undefined : documents.get(besidePath.value));

function rememberSelection(doc: EditorDocument, field?: HTMLTextAreaElement | null) {
  if (doc.draft && field && typeof field.selectionStart === "number") {
    doc.selection = { start: field.selectionStart, end: field.selectionEnd,
      direction: field.selectionDirection, scroll: field.scrollTop };
  }
}

function restoreSelection(doc: EditorDocument, field?: HTMLTextAreaElement | null) {
  if (!doc.selection || !field) return;
  const { start, end, direction, scroll } = doc.selection;
  field.setSelectionRange(start, end, direction);
  field.scrollTop = scroll;
}

function editorInFocus(doc: EditorDocument) {
  return (focusedPane.value === "primary" && activeDocument.value === doc)
    || (focusedPane.value === "beside" && besideDocument.value === doc);
}

// The beside pane holds an existing tab while Notebook navigation keeps its
// own selection. A tab already bound here is focused instead of opened twice.
async function openBeside(path: string) {
  const session = notebook.value?.session;
  if (session === undefined || choosing.value || invalidated.value || path === selectedPath.value || openingSource.value
    || (besidePath.value !== null && besidePath.value !== path) || besideReading.value) return;
  const doc = documentFor(path);
  const request = ++besideRequest;
  const isCurrent = () => request === besideRequest && notebook.value?.session === session
    && besidePath.value === path && documents.get(path) === doc;
  besidePath.value = path;
  besideError.value = false;
  focusedPane.value = "beside";
  const focusBeside = () => {
    if (isCurrent() && focusedPane.value === "beside") {
      (besideEditor.value?.field ?? besidePane.value)?.focus();
    }
  };
  if (doc.draft) {
    await nextTick();
    if (isCurrent()) restoreSelection(doc, besideEditor.value?.field);
    focusBeside();
    return;
  }
  doc.note = null;
  doc.status = "";
  besideReading.value = true;
  void nextTick(focusBeside);
  try {
    const result = await readNote(session, path, ++readOrder);
    if (!isCurrent()) return;
    if (result.session !== session || result.path !== path) throw new Error("Unexpected note");
    doc.note = result;
  } catch (error) {
    if (!isCurrent()) return;
    if (error === "notebook_changed" || error === "inactive_session") await invalidateNotebook();
    else besideError.value = true;
  } finally {
    if (isCurrent()) besideReading.value = false;
  }
}
const closeBlocked = ref(false);
const editButton = ref<HTMLButtonElement | null>(null);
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
const closeHint = computed(() => {
  const current = (focusedPane.value === "beside" ? besideDocument.value : activeDocument.value)?.draft;
  if (!current) return "Switch to a tab with a draft to finish editing before closing.";
  if (current.result === "invalidated") return "Copy any draft text you want to keep, then discard your draft before closing.";
  if (current.result) return "Reread the original note or discard your draft before closing.";
  return "Finish saving or discard your draft before closing.";
});
const canEdit = computed(() => !props.closeGuardUnavailable && !choosing.value && !reading.value
  && notebook.value?.diagnosticCount === 0 && !!note.value?.revision && editorFormat.value !== null);

function protectClose() {
  if (![...documents.values()].some(doc => doc.draft?.result || isDirty(doc)
    || doc.saving || doc.recovering || doc.composing)) return false;
  closeBlocked.value = true;
  return true;
}

defineExpose({ protectClose });

const besideFormat = computed(() => besideDocument.value?.note
  ? editableSource(besideDocument.value.note.content) : null);
const canEditBeside = computed(() => !props.closeGuardUnavailable && !choosing.value && !invalidated.value
  && !besideReading.value && notebook.value?.diagnosticCount === 0
  && !!besideDocument.value?.note?.revision && besideFormat.value !== null);

async function edit(beside = false) {
  const doc = beside ? besideDocument.value : activeDocument.value;
  const current = doc?.note;
  const format = beside ? besideFormat.value : editorFormat.value;
  if (!doc || !(beside ? canEditBeside.value : canEdit.value) || !current?.revision || !format || doc.draft) return;
  focusedPane.value = beside ? "beside" : "primary";
  if (!beside) sourceMatch.value = null;
  doc.draft = { session: current.session, path: current.path, revision: current.revision,
    original: current.content, format };
  doc.history = shallowReactive({ undo: [], redo: [] });
  doc.text = format.text;
  doc.external = null;
  doc.status = "";
  await nextTick();
  if (editorInFocus(doc)) (beside ? besideEditor.value?.field : editor.value)?.focus();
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
  const request = readRequest;
  if (!editorInFocus(doc)) return;
  void nextTick(() => {
    if (notebook.value && request === readRequest && editorInFocus(doc) && !doc.draft) {
      const target = besideDocument.value === doc ? besideEditButton.value ?? besidePane.value
        : editButton.value ?? reader.value;
      target?.focus();
    }
  });
}

function discard(doc = activeDocument.value) {
  if (!doc?.draft || doc.saving || doc.recovering || doc.composing) return;
  const path = doc.draft.path;
  const unavailable = doc.draft.result === "invalidated";
  if (doc.external) doc.note = doc.external;
  else if (doc.draft.result) doc.note = null;
  finishEdit(doc, "");
  if (unavailable) {
    documents.delete(path);
    void invalidateNotebook();
  } else if (!doc.note && doc === besideDocument.value) {
    void openBeside(path);
  } else if (!doc.note) {
    clearNote();
    const request = readRequest;
    void nextTick(() => {
      if (request === readRequest) reader.value?.focus();
    });
  }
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

async function save(doc = activeDocument.value) {
  const current = doc?.draft;
  if (!doc || !current || current.result || doc.saving || doc.recovering || doc.composing) return;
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
  if (result === "invalidated") void invalidateNotebook();
  doc.status = result === "durability" ? "Replacement occurred. Durability is unconfirmed. Reread the file."
    : result === "invalidated" ? "Notebook unavailable. You can copy your draft."
    : result === "stale" ? "The original note changed. Reread it to compare with your draft."
    : result === "committed" ? "Saved. Refreshing the note…"
    : "The save outcome is unknown. Reread the original note before retrying.";
  if (result === "committed") await recover(doc);
}

async function recover(doc = activeDocument.value) {
  const current = doc?.draft;
  if (!doc || !current?.result || current.result === "invalidated" || doc.saving || doc.recovering || doc.composing) return;
  const { session, path, revision, original, submitted, result } = current;
  const warning = result === "durability" ? "Durability is unconfirmed. " : "";
  doc.recovering = true;
  try {
    const latest = await awaitAcknowledgement(readNote(session, path, ++readOrder, revision));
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
      void invalidateNotebook();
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

onMounted(() => {
  window.addEventListener("pointerdown", usePointerFocus, true);
  window.addEventListener("keydown", useKeyboardFocus, true);
  window.addEventListener("resize", measureSidebar);
  measureSidebar();
  openButton.value?.focus();
  if (mac) {
    void listen<{ generation: number; redo: boolean }>("markdown-history-menu", ({ payload }) => {
      const { generation, redo } = payload;
      const target = menuTarget.value;
      if (!menuReady.value || generation !== menuGeneration || generation === deliveredGeneration
        || !target?.history[redo ? "redo" : "undo"]) return;
      deliveredGeneration = generation;
      target.editor?.moveMenuHistory(redo);
    }, { target: { kind: "WebviewWindow", label: "main" } }).then(unlisten => {
      if (menuDisposed) void Promise.resolve(unlisten()).catch(() => {});
      else {
        unlistenMenu = unlisten;
        menuReady.value = true;
      }
    }).catch(() => { /* Keep the native menu if listening is unavailable. */ });
  }
});

onUnmounted(() => {
  menuDisposed = true;
  if (menuReady.value) {
    menuReady.value = false;
    publishHistoryMenu(null);
    void Promise.resolve(unlistenMenu?.()).catch(() => {});
  }
  window.removeEventListener("pointerdown", usePointerFocus, true);
  window.removeEventListener("keydown", useKeyboardFocus, true);
  window.removeEventListener("resize", measureSidebar);
  stopSidebarDrag();
});

let chooseRequest = 0;
let readRequest = 0;
let readOrder = 0;

const query = ref("");
const submittedQuery = ref("");
const results = shallowRef<(SearchResults & { phrase: string }) | null>(null);
const resultsVisible = ref(false);
const searching = ref(false);
const openingSource = ref(false);
const searchError = ref("");
const selectedResult = ref<number | null>(null);
const sourceMatch = shallowRef<{ line: number; phrase: string } | null>(null);
const resultsList = ref<HTMLOListElement | null>(null);
const searchInput = ref<HTMLInputElement | null>(null);
const navigationBlocked = computed(() => choosing.value || hasDrafts.value || invalidated.value);
let backlinkRequest = 0;
const backlinks = shallowRef<Backlinks | null>(null);
const backlinkStatus = ref("");
const findingBacklinks = ref(false);

watch([selectedPath, note, draft, invalidated], () => {
  ++backlinkRequest;
  backlinks.value = null;
  backlinkStatus.value = "";
  findingBacklinks.value = false;
}, { flush: "sync" });

async function findBacklinks() {
  const current = note.value;
  if (!current || navigationBlocked.value || findingBacklinks.value || notebook.value?.diagnosticCount !== 0) return;
  const request = ++backlinkRequest;
  const isCurrent = () => request === backlinkRequest;
  findingBacklinks.value = true;
  backlinkStatus.value = "Finding backlinks…";
  backlinks.value = null;
  try {
    const reply = await noteBacklinks(current.session, current.path);
    if (!isCurrent()) return;
    if (reply.session !== current.session || reply.path !== current.path) throw new Error("Unexpected backlinks");
    backlinks.value = reply;
    backlinkStatus.value = reply.hits.length === 0 ? "No backlinks in the supported Markdown subset."
      : reply.truncated ? "Showing the first 50 backlink lines." : "";
  } catch (error) {
    if (!isCurrent()) return;
    if (error === "notebook_changed" || error === "inactive_session") await invalidateNotebook();
    else backlinkStatus.value = "Could not inspect all listed notes for backlinks.";
  } finally {
    if (isCurrent()) findingBacklinks.value = false;
  }
}

let searchOrder = 0;
let resultsScroll = 0;

function resetSearch() {
  ++searchOrder;
  query.value = "";
  submittedQuery.value = "";
  results.value = null;
  resultsVisible.value = false;
  searching.value = false;
  searchError.value = "";
  selectedResult.value = null;
  resultsScroll = 0;
}

async function invalidateNotebook() {
  invalidated.value = true;
  ++readRequest;
  resetSearch();
  openingSource.value = false;
  sourceMatch.value = null;
  ++besideRequest;
  besideReading.value = false;
  if (!besideDocument.value?.draft) resetBeside();
  for (const [path, doc] of documents) {
    if (!doc.draft) {
      documents.delete(path);
      continue;
    }
    doc.external = null;
    doc.draft = { ...doc.draft, result: "invalidated" };
    doc.status = "Notebook unavailable. You can copy your draft.";
  }
  tabs.value = tabs.value.filter(path => documents.has(path));
  // Keep every draft accessible when the Notebook loses its identity.
  if (hasDrafts.value) {
    if (!draft.value) {
      selectedPath.value = tabs.value.find(path => path !== besidePath.value) ?? null;
      const request = readRequest;
      await nextTick();
      if (request === readRequest && focusedPane.value !== "beside") {
        if (selectedPath.value !== null) editor.value?.focus();
        else besideEditor.value?.field?.focus();
      }
    }
    return;
  }
  clearNote();
  clearTabs();
  folderPath.value = null;
  notebook.value = null;
  notebookError.value = "unavailable";
  const invalidation = readRequest;
  await nextTick();
  if (!choosing.value && invalidation === readRequest) openButton.value?.focus();
}

async function search(phrase: string) {
  const session = notebook.value?.session;
  if (navigationBlocked.value || session === undefined) return;
  clearNote();
  const request = ++searchOrder;
  const isCurrent = () => request === searchOrder && notebook.value?.session === session;
  submittedQuery.value = phrase;
  query.value = phrase;
  results.value = null;
  selectedResult.value = null;
  resultsVisible.value = true;
  searching.value = true;
  searchError.value = "";
  if (reader.value) reader.value.scrollTop = 0;
  try {
    const reply = await searchNotebook(session, request, phrase);
    if (!isCurrent()) return;
    if (reply.session !== session || reply.generation !== request) throw new Error("Unexpected search");
    results.value = { ...reply, phrase };
  } catch (error) {
    if (!isCurrent()) return;
    if (error === "notebook_changed" || error === "inactive_session") {
      await invalidateNotebook();
    } else {
      searchError.value = error === "invalid_search"
        ? "Enter a phrase of 1–96 UTF-8 bytes with non-whitespace text and no control characters."
        : "Could not search this Notebook. Try Search again.";
    }
  } finally {
    if (isCurrent()) searching.value = false;
  }
}

async function openSource(ordinal: number) {
  const current = results.value;
  const hit = current?.hits[ordinal];
  if (navigationBlocked.value || !resultsVisible.value || !current || !hit
    || notebook.value?.session !== current.session) return;
  if (hit.path === besidePath.value) closeSplit(false);
  focusedPane.value = "primary";
  const { session, generation } = current;
  const request = ++readRequest;
  const isCurrent = () => request === readRequest && results.value === current
    && notebook.value?.session === session;
  selectedResult.value = ordinal;
  resultsScroll = reader.value?.scrollTop ?? 0;
  sourceMatch.value = null;
  openingSource.value = true;
  searchError.value = "";
  try {
    const reply = await showSource(session, generation, ordinal, ++readOrder);
    if (!isCurrent()) return;
    if (reply.session !== session || reply.generation !== generation || reply.ordinal !== ordinal
      || reply.path !== hit.path || reply.line !== hit.line) throw new Error("Unexpected source");
    if (selectedPath.value !== hit.path && activeDocument.value) {
      activeDocument.value.note = null;
      activeDocument.value.status = "";
    }
    selectedPath.value = hit.path;
    rememberTab(hit.path);
    resultsVisible.value = false;
    const doc = documentFor(hit.path);
    doc.note = reply;
    doc.status = "";
    mode.value = "source";
    const match = { line: hit.line, phrase: current.phrase };
    sourceMatch.value = match;
    await nextTick();
    if (isCurrent() && !navigationBlocked.value && sourceMatch.value === match && mode.value === "source") {
      const target = reader.value?.querySelector<HTMLElement>("[data-source-line]");
      target?.focus({ preventScroll: true });
      target?.scrollIntoView({ block: "center" });
    }
  } catch (error) {
    if (!isCurrent()) return;
    if (error === "notebook_changed" || error === "inactive_session") {
      await invalidateNotebook();
    } else {
      searchError.value = error === "source_changed"
        ? "The source changed or is unavailable. Search again to refresh the results."
        : "Could not verify this source. Search again to refresh the results.";
    }
  } finally {
    if (isCurrent()) openingSource.value = false;
  }
}

async function backToResults() {
  if (navigationBlocked.value || !results.value || selectedResult.value === null) return;
  clearNote();
  const request = readRequest;
  query.value = submittedQuery.value;
  resultsVisible.value = true;
  await nextTick();
  if (request !== readRequest || !resultsVisible.value || navigationBlocked.value) return;
  if (reader.value) reader.value.scrollTop = resultsScroll;
  const button = resultsList.value?.querySelector<HTMLButtonElement>('[aria-current="true"]');
  (button ?? searchInput.value)?.focus({ preventScroll: true });
}

function clearNote() {
  const doc = activeDocument.value;
  if (doc && !doc.draft) {
    doc.note = null;
    doc.status = "";
  }
  ++readRequest;
  sourceMatch.value = null;
  openingSource.value = false;
  selectedPath.value = null;
  mode.value = "read";
  reading.value = false;
  noteError.value = "";
}

async function showFolder(path: string | null) {
  const current = notebook.value;
  if (!current || choosing.value || draft.value || (path !== null && !folders.value.has(path))) return;
  folderPath.value = path;
  await nextTick();
  if (notebook.value === current && folderPath.value === path && !choosing.value && !draft.value) {
    locationHeading.value?.focus();
  }
}

function revealContainingFolder() {
  const path = selectedPath.value;
  if (path !== null) return showFolder(path.slice(0, Math.max(0, path.lastIndexOf("/"))));
}

async function choose() {
  if (choosing.value || hasDrafts.value) return;
  const request = ++chooseRequest;
  choosing.value = true;
  let opened = false;

  try {
    const selection = await chooseNotebook();
    if (request !== chooseRequest || selection === null) return;
    clearNote();
    clearTabs();
    folderPath.value = null;
    resetSearch();
    notebook.value = selection;
    readOrder = 0;
    notebookError.value = null;
    opened = true;
  } catch (error) {
    if (request !== chooseRequest) return;
    clearNote();
    clearTabs();
    folderPath.value = null;
    resetSearch();
    notebook.value = null;
    notebookError.value = error === "notebook_changed" ? "unavailable" : "open";
  } finally {
    if (request === chooseRequest) {
      choosing.value = false;
      await nextTick();
      if (request === chooseRequest) {
        const firstNote = opened ? notesNav.value?.querySelector<HTMLButtonElement>("button") : null;
        if (firstNote) firstNote.focus();
        else openButton.value?.focus({ preventScroll: true });
      }
    }
  }
}

async function open(path: string, fromTab = false) {
  const session = notebook.value?.session;
  if (choosing.value || composing.value || session === undefined
    || (invalidated.value && !documents.get(path)?.draft)) return;
  if (path === besidePath.value) {
    focusedPane.value = "beside";
    const field = besideEditor.value?.field;
    if (field) field.focus({ preventScroll: true });
    else besidePane.value?.focus();
    return;
  }
  focusedPane.value = "primary";
  const doc = documentFor(path);
  const focusDraft = fromTab && besidePath.value !== null;
  if (draft.value && selectedPath.value === path) {
    if (focusDraft) editor.value?.focus({ preventScroll: true });
    return;
  }
  const origin = activeDocument.value;
  if (origin?.draft) {
    rememberSelection(origin, editor.value);
  } else if (origin && origin !== doc) {
    // Clean tabs reread after the user leaves their view.
    origin.note = null;
    origin.status = "";
  }

  const request = ++readRequest;
  const isCurrent = () => request === readRequest && notebook.value?.session === session;
  if (searching.value) {
    ++searchOrder;
    searching.value = false;
  }
  selectedResult.value = null;
  resultsVisible.value = false;
  openingSource.value = false;
  sourceMatch.value = null;
  selectedPath.value = path;
  mode.value = "read";
  if (reader.value) reader.value.scrollTop = 0;
  noteError.value = "";
  if (doc.draft || (origin !== doc && doc.status && doc.note)) {
    reading.value = false;
    await nextTick();
    if (isCurrent()) {
      if (focusDraft && besidePath.value !== null && doc.draft && editorInFocus(doc)) {
        editor.value?.focus({ preventScroll: true });
      }
      restoreSelection(doc, editor.value);
    }
    return;
  }
  doc.note = null;
  doc.status = "";
  reading.value = true;

  try {
    const result = await readNote(session, path, ++readOrder);
    if (!isCurrent()) return;
    if (result.session === session && result.path === path) {
      doc.note = result;
      rememberTab(path);
    } else {
      noteError.value = "Could not read this note.";
    }
  } catch (error) {
    if (!isCurrent()) return;
    if (error === "notebook_changed" || error === "inactive_session") {
      await invalidateNotebook();
    } else {
      noteError.value = "Could not read this note.";
    }
  } finally {
    if (isCurrent()) reading.value = false;
  }
}
function retry(path: string) {
  if (choosing.value || draft.value) return;
  reader.value?.focus({ preventScroll: true });
  return open(path);
}

async function setMode(value: "read" | "source", event: MouseEvent) {
  if (choosing.value || draft.value || mode.value === value) return;
  const control = event.currentTarget as HTMLButtonElement;
  const request = readRequest;
  mode.value = value;
  await nextTick();
  if (request === readRequest && mode.value === value) {
    control.scrollIntoView({ block: "nearest", inline: "nearest" });
  }
}
</script>

<template>
  <header v-if="notebook" class="toolbar" @focusin="focusedPane = null" :class="{ 'keyboard-focus': keyboardFocus }">
    <h1>RuneKnowledge</h1>
    <p class="picker-status muted" role="status">{{ choosing ? 'Opening Notebook…' : '' }}</p>
    <button ref="openButton" class="control" :class="{ 'is-pending': choosing }" type="button"
      :aria-disabled="choosing || hasDrafts" :disabled="hasDrafts" @click="choose">Open Notebook</button>
  </header>
  <main @focusin="focusedPane = null" :class="{ 'has-notebook': notebook, 'keyboard-focus': keyboardFocus }">
    <div v-if="!notebook" class="welcome">
      <h1>RuneKnowledge</h1>
      <div v-if="notebookError" role="alert">
        <h2>{{ notebookError === 'open' ? 'Could not open this Notebook' : 'Notebook unavailable' }}</h2>
        <p>{{ notebookError === 'open' ? 'Choose a readable folder to try again.' : 'Open the folder again to refresh its notes.' }}</p>
      </div>
      <p v-else>Open a folder of Markdown notes. Your files stay where they are.</p>
      <button ref="openButton" class="primary" :class="{ 'is-pending': choosing }" type="button"
        :aria-disabled="choosing || hasDrafts" :disabled="hasDrafts" @click="choose">Open Notebook</button>
      <p class="muted" role="status">{{ choosing ? 'Opening Notebook…' : 'Works offline' }}</p>
    </div>
    <div v-else :key="notebook.session" ref="notebookLayout" class="notebook"
      :style="sidebarWidth === null ? undefined : { '--sidebar-width': sidebarWidth + 'px' }">
      <nav id="notebook-notes" :aria-label="'Notes in ' + notebook.label"
        :aria-describedby="draft ? 'note-switch-hint' : undefined">
        <h2 class="path-label"><bdi>{{ notebook.label }}</bdi></h2>
        <p v-if="draft" id="note-switch-hint" class="muted">{{ noteSwitchHint }}</p>
        <p v-if="notebook.diagnosticCount" class="warning" role="status">
          <strong>Partial inspection.</strong> Entries skipped: {{ notebook.diagnosticCount }}.
        </p>
        <div class="folder-controls" role="group" aria-label="Folder navigation">
          <button v-if="folder" type="button" class="control" :aria-disabled="choosing || !!draft"
            :disabled="!!draft" @click="showFolder(null)">All notes</button>
          <button v-else type="button" class="control" :aria-disabled="choosing || !!draft"
            :disabled="!!draft" @click="showFolder('')">Browse folders</button>
          <button v-if="folder && folderPath" type="button" class="control" aria-label="Up to parent folder"
            :aria-disabled="choosing || !!draft" :disabled="!!draft" @click="showFolder(folder.parent)">Up</button>
          <button v-if="selectedPath !== null && !invalidated" type="button" class="control"
            :aria-disabled="choosing || !!draft" :disabled="!!draft" @click="revealContainingFolder">Show containing folder</button>
        </div>
        <h3 ref="locationHeading" class="sidebar-location path-label" tabindex="-1">
          <bdi v-if="folderPath">{{ folderPath }}/</bdi>
          <span v-else>{{ folder ? 'Notebook root' : 'All notes' }}</span>
        </h3>
        <ul v-if="folder?.children.length" class="note-list" role="list" aria-label="Child folders">
          <li v-for="child in folder.children" :key="child.path">
            <button type="button" :aria-label="'Open folder ' + child.path + '/'" :aria-disabled="choosing || !!draft"
              :disabled="!!draft" @click="showFolder(child.path)">
              <bdi class="path-label">{{ child.name }}/</bdi>
            </button>
          </li>
        </ul>
        <div ref="notesNav">
          <template v-for="group in visibleGroups" :key="group.notes[0]?.path">
            <h4 v-if="!folder" class="group-label path-label"><bdi v-if="group.parent">{{ group.parent }}/</bdi><span v-else>Notebook root</span></h4>
            <ul v-if="group.notes.length" class="note-list" role="list">
              <li v-for="entry in group.notes" :key="entry.path">
                <button type="button" :aria-current="selectedPath === entry.path ? 'true' : undefined"
                  :aria-label="entry.path" :aria-disabled="choosing || composing || invalidated"
                  :disabled="composing || invalidated"
                  @click="open(entry.path)">
                  <bdi class="path-label">{{ entry.name }}</bdi>
                </button>
              </li>
            </ul>
          </template>
        </div>
      </nav>
      <div v-if="!stacked" class="sidebar-divider" role="separator" tabindex="0"
        aria-orientation="vertical" aria-label="Notebook sidebar width" aria-controls="notebook-notes"
        :aria-valuenow="sidebarCurrent" :aria-valuemin="sidebarMin" :aria-valuemax="sidebarMax"
        @keydown="resizeSidebarWithKey" @pointerdown="startSidebarDrag" @pointermove="moveSidebarDrag"
        @pointerup="stopSidebarDrag" @pointercancel="stopSidebarDrag" @lostpointercapture="stopSidebarDrag" />
      <section ref="reader" class="reading-pane" tabindex="0" aria-label="Note contents">
        <div class="reading-column" :class="{ 'wide-reading': draft || besidePath !== null }">
          <nav v-if="tabs.length" class="open-notes" aria-label="Open notes">
            <span v-if="hasDrafts" id="draft-tab-hint" hidden>Has a draft</span>
            <div v-for="path in tabs" :key="path" class="open-note">
              <button class="control" type="button" :disabled="choosing || composing"
                :aria-current="(focusedPane === 'beside' ? besidePath : selectedPath) === path ? 'true' : undefined"
                :aria-label="'Switch to ' + path" :aria-describedby="documents.get(path)?.draft ? 'draft-tab-hint' : undefined"
                @click="open(path, true)"><bdi class="path-label">{{ path }}</bdi><span v-if="documents.get(path)?.draft"> (draft)</span></button>
              <button v-if="path !== selectedPath && besidePath === null && !invalidated"
                class="control" type="button" :disabled="choosing || composing || openingSource"
                :aria-label="'Open beside ' + path" @click="openBeside(path)">Open beside</button>
              <button class="control" type="button" :disabled="choosing || composing || !!documents.get(path)?.draft"
                :aria-label="'Close tab ' + path" @click="closeTab(path)">×</button>
            </div>
          </nav>
          <p v-if="closeBlocked" role="status">{{ closeHint }}</p>
          <div :class="{ 'note-split': besidePath !== null }">
          <div class="active-note" @focusin.stop="focusedPane = 'primary'">
          <form class="notebook-search" @submit.prevent="search(query)">
            <label for="notebook-search">Search this Notebook</label>
            <input id="notebook-search" ref="searchInput" :value="query" type="search"
              @input="query = ($event.target as HTMLInputElement).value"
              :disabled="navigationBlocked" autocomplete="off" />
            <button class="control" type="submit" :disabled="navigationBlocked">Search</button>
          </form>
          <button v-if="!resultsVisible && selectedResult !== null && results" class="control" type="button"
            :disabled="navigationBlocked" @click="backToResults">Back to results</button>
          <div v-if="resultsVisible">
            <h2>Search results</h2>
            <p role="status">{{ searching ? 'Searching this Notebook…' : openingSource ? 'Verifying source…' : '' }}</p>
            <p v-if="searchError" role="alert">{{ searchError }}</p>
            <button v-if="searchError && results" class="control" type="button"
              :disabled="navigationBlocked" @click="search(submittedQuery)">Search again</button>
            <template v-if="results">
              <p v-if="results.incomplete" role="status">Search incomplete. Some notes or matches could not be included.</p>
              <p v-if="results.truncated" role="status">More matches exist. Search is limited to the first 50 matching lines.</p>
              <p v-if="!results.hits.length" role="status">{{ results.incomplete
                ? 'No matches could be shown.' : 'No matches in this Notebook.' }}</p>
              <ol v-else ref="resultsList" class="search-results" aria-label="Matching source lines">
                <li v-for="(hit, ordinal) in results.hits" :key="ordinal">
                  <p class="path-label"><bdi>{{ hit.path }}</bdi> · Line {{ hit.line }}</p>
                  <p class="search-excerpt" dir="auto">{{ hit.excerpt }}</p>
                  <button class="control" type="button" :aria-current="selectedResult === ordinal ? 'true' : undefined"
                    :aria-label="`Show source: ${hit.path}, line ${hit.line}`"
                    :disabled="navigationBlocked" @click="openSource(ordinal)">Show source</button>
                </li>
              </ol>
            </template>
          </div>
          <template v-else>
            <template v-if="selectedPath !== null">
              <ol class="breadcrumbs" aria-label="Containing folders" role="list">
                <li class="path-label"><bdi>{{ notebook.label }}</bdi></li>
                <li v-for="(part, index) in breadcrumbs.slice(0, -1)" :key="index" class="path-label">
                  <span aria-hidden="true">/</span> <bdi>{{ part }}</bdi>
                </li>
              </ol>
              <h2 class="note-title path-label"><bdi>{{ breadcrumbs.at(-1) }}</bdi></h2>
            </template>
            <p v-if="saveStatus" role="status">{{ saveStatus }}</p>
            <DraftEditor v-if="draft && primaryBinding && activeDocument" :key="primaryBinding.key"
              ref="primaryEditor" id="source-draft" :binding="primaryBinding"
              :draft="draft" :source="source" :external="external" :dirty="dirty"
              :saving="activeDocument.saving" :recovering="activeDocument.recovering"
              @keyboard="keyboardFocus = true" />
            <p v-else-if="reading" role="status">Reading note…</p>
            <div v-else-if="noteError" role="alert">
              <p>{{ noteError }} You can retry or reopen the Notebook.</p>
              <button v-if="selectedPath !== null" class="control" type="button"
                :aria-disabled="choosing || !!draft" :disabled="!!draft" @click="retry(selectedPath)">Retry note</button>
            </div>
            <template v-else-if="note">
              <div class="modes" role="group" aria-label="Note view">
                <button class="control" type="button" :aria-pressed="mode === 'read'" :aria-disabled="choosing || !!draft" :disabled="!!draft"
                  @click="setMode('read', $event)">Read</button>
                <button class="control" type="button" :aria-pressed="mode === 'source'" :aria-disabled="choosing || !!draft" :disabled="!!draft"
                  @click="setMode('source', $event)">Source</button>
                <button v-if="canEdit" ref="editButton" class="control" type="button" @click="edit()">Edit Source</button>
              </div>
              <p v-if="closeGuardUnavailable" class="muted">Editing is unavailable because the window close guard could not start.</p>
              <p v-else-if="notebook.diagnosticCount" class="muted">Editing requires a complete Notebook inspection.</p>
              <p v-else-if="!editorFormat" class="muted">Mixed line endings or standalone carriage returns require an external editor.</p>
              <p v-else-if="!note.revision" class="muted">A safe editing snapshot is unavailable. This view is read-only.</p>
              <NoteReader :content="note.content" :mode="mode" :line="sourceMatch?.line" :phrase="sourceMatch?.phrase" />
              <section class="note-backlinks" aria-label="Backlinks">
                <button v-if="notebook.diagnosticCount === 0" class="control" type="button"
                  :disabled="navigationBlocked || findingBacklinks" @click="findBacklinks">
                  {{ backlinks ? 'Refresh backlinks' : 'Find backlinks' }}
                </button>
                <p v-if="backlinkStatus" role="status">{{ backlinkStatus }}</p>
                <ul v-if="backlinks?.hits.length">
                  <li v-for="hit in backlinks.hits" :key="hit.path + ':' + hit.line">
                    <button class="control" type="button" :disabled="choosing" :aria-label="`Open backlink source ${hit.path}, line ${hit.line}`" @click="open(hit.path)">
                      <bdi>{{ hit.path }}</bdi> · line {{ hit.line }}
                    </button>
                  </li>
                </ul>
              </section>
            </template>
            <template v-else-if="!notebook.paths.length">
              <h2>{{ notebook.diagnosticCount ? 'No readable notes found' : 'No Markdown notes found' }}</h2>
              <p class="muted">{{ notebook.diagnosticCount
                ? 'Check the folder and reopen it, or choose another Notebook.'
                : 'Open a folder containing .md files to read them here.' }}</p>
            </template>
            <p v-else class="muted">Select a note to read it.</p>
          </template>
          </div>
          <section v-if="besidePath !== null" :key="besidePath" ref="besidePane"
            class="beside-note" tabindex="0" aria-labelledby="beside-title" @focusin.stop="focusedPane = 'beside'">
            <h2 id="beside-title" class="path-label"><bdi>{{ besidePath }}</bdi></h2>
            <div class="modes">
              <button type="button" class="control" :disabled="besideDocument?.composing" @click="closeSplit()">Close split</button>
              <button v-if="canEditBeside && !besideDocument?.draft" type="button" class="control"
                ref="besideEditButton" @click="edit(true)">Edit Source</button>
            </div>
            <p v-if="besideDocument?.status" role="status">{{ besideDocument.status }}</p>
            <DraftEditor v-if="besideDocument?.draft && besideBinding" :key="besideBinding.key"
              ref="besideEditor" id="beside-source-draft" :binding="besideBinding"
              :draft="besideDocument.draft" :source="draftSource(besideDocument)" :external="besideDocument.external"
              :saving="besideDocument.saving" :recovering="besideDocument.recovering"
              :dirty="isDirty(besideDocument)" @keyboard="keyboardFocus = true" />
            <p v-else-if="besideReading" role="status">Reading note…</p>
            <div v-else-if="besideError" role="alert">
              <p>Could not read this note.</p>
              <button type="button" class="control" @click="openBeside(besidePath)">Retry beside note</button>
            </div>
            <template v-else-if="besideDocument?.note">
              <p v-if="!canEditBeside" class="muted">This view is read-only.</p>
              <NoteReader :content="besideDocument.note.content" mode="read" />
            </template>
          </section>
          </div>
        </div>
      </section>
    </div>
  </main>
</template>
