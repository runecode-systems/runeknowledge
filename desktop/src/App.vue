<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import DraftRecovery from "./DraftRecovery.vue";
import DraftEditor from "./DraftEditor.vue";
import RetainedRecovery from "./RetainedRecovery.vue";
import { documentStatus } from "./document-status";
import type { SketchNotice, SketchTarget } from "./sketch-reference";
import NoteReader from "./NoteReader.vue";
import NoteHeading from "./NoteHeading.vue";
import InkSettings from "./InkSettings.vue";
import NoteActions from "./NoteActions.vue";
import NotebookSearch from "./NotebookSearch.vue";
import { useNotebookSearch } from "./useNotebookSearch";
import NewNoteDialog from "./NewNoteDialog.vue";
import NotebookSidebar from "./NotebookSidebar.vue";
import { notebookFolders, type FolderNavigation } from "./reader";
import { useSidebarResize } from "./useSidebarResize";
import { noteBacklinks, type Backlinks, chooseNotebook, publicationPaused, readNote, type Note, type Notebook } from "./notebook";

import { useNotebookDocuments, type EditorDocument } from "./useNotebookDocuments";

const props = defineProps<{ closeGuardUnavailable?: boolean }>();
const notebook = shallowRef<Notebook | null>(null);
const tabs = ref<string[]>([]);
const besidePath = ref<string | null>(null);
const focusedPane = ref<"primary" | "beside" | null>("primary");
const inkHost = ref<HTMLElement | null>(null);
function noteInkTarget(note: Note): SketchTarget | undefined {
  if (note.revision) return { session: note.session, path: note.path, revision: note.revision };
}
const sketchNotices = ref<(SketchNotice & { id: number; notebookLabel: string })[]>([]);
let nextSketchNoticeId = 0;
function reportSketch(notice: SketchNotice, notebookLabel: string) {
  sketchNotices.value.push({ ...notice, id: nextSketchNoticeId++, notebookLabel });
}

const besideReading = ref(false);
const besideError = ref(false);
let besideRequest = 0;

function rememberTab(path: string) {
  if (!tabs.value.includes(path)) tabs.value.push(path);
}

async function closeTab(path: string) {
  if (choosing.value || composing.value || findDocument(path)?.draft) return;
  const index = tabs.value.indexOf(path);
  tabs.value = tabs.value.filter(tab => tab !== path);
  if (besidePath.value === path) closeSplit(false);
  removeDocument(path);
  const next = tabs.value[Math.min(index, tabs.value.length - 1)];
  if (selectedPath.value === path) {
    if (next === undefined) clearNote();
    else {
      if (next === besidePath.value) clearNote();
      void open(next);
    }
  }
  const request = readRequest;
  await nextTick();
  if (request !== readRequest) return;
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
  const request = readRequest;
  const split = besideRequest;
  await nextTick();
  if (request !== readRequest || split !== besideRequest) return;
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
  resetDocuments();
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
const sidebar = ref<InstanceType<typeof NotebookSidebar> | null>(null);
const reader = ref<HTMLElement | null>(null);
const folderPath = ref<string | null>(null);
const newNoteButton = ref<HTMLButtonElement | null>(null);
const newNoteOpen = ref(false);
const creationUncertain = ref(false);
const newNoteUnavailable = computed(() => choosing.value || composing.value || invalidated.value || creationUncertain.value
  || props.closeGuardUnavailable || notebook.value?.diagnosticCount !== 0);
const folders = computed(() => notebookFolders(notebook.value?.paths ?? []));
const splitUnavailable = computed(() => choosing.value || composing.value || invalidated.value
  || openingSource.value || resultsVisible.value || reading.value || besidePath.value !== null || (!note.value && !draft.value)
  || (notebook.value?.paths.length ?? 0) < 2);

const keyboardFocus = ref(false);
const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
function usePointerFocus() { keyboardFocus.value = false; }
function useKeyboardFocus(event: KeyboardEvent) {
  if (event.defaultPrevented || newNoteOpen.value) return;
  const doc = focusedPane.value === "beside" ? besideDocument.value
    : focusedPane.value === "primary" ? activeDocument.value : undefined;
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  if (doc?.draft && event.key.toLowerCase() === "s" && modifier
    && !event.altKey && !event.shiftKey) {
    if (event.isComposing || event.keyCode === 229 || doc.composing) return;
    event.preventDefault();
    if (!event.repeat) {
      const editor = focusedPane.value === "beside" ? besideEditor.value : primaryEditor.value;
      void editor?.saveDraft();
    }
    return;
  }
  if (event.key === "Tab" && !event.altKey && !event.ctrlKey && !event.metaKey) {
    keyboardFocus.value = true;
  }
}

const notebookLayout = ref<HTMLElement | null>(null);
const resize = useSidebarResize(notebookLayout, () => { keyboardFocus.value = true; });
const { sidebarWidth, sidebarDragging } = resize;

const invalidated = ref(false);
const {
  documentFor, findDocument, removeDocument, resetDocuments, invalidateDocuments,
  activeDocument, besideDocument, note, draft, composing, external, saveStatus, hasDrafts,
  closeBlocked, closePending, closeError, canCancelClose, cancelClose, closeHint, protectClose, requestClose, editorFormat, besideFormat, noteSwitchHint,
  startEdit, primaryBinding, besideBinding, draftSource, isDirty, source, dirty,
  restoreDraft, discardRecovery, retireRecoveryOffers, checkpointStatus, primaryCheckpointRetry, besideCheckpointRetry, checkExternal,
} = useNotebookDocuments(selectedPath, besidePath, {
  nextReadOrder,
  invalidateNotebook,
  focusAfterEdit,
  reopenAfterDiscard,
});
defineExpose({ protectClose, requestClose });

const primaryEditor = ref<InstanceType<typeof DraftEditor> | null>(null);
const besideEditor = ref<InstanceType<typeof DraftEditor> | null>(null);

function leavePane(event: FocusEvent, editor: InstanceType<typeof DraftEditor> | null) {
  const pane = event.currentTarget as HTMLElement;
  const next = event.relatedTarget as Node | null;
  if (!pane.contains(next) && !editor?.containsInkFocus(next)) editor?.interruptSketch();
}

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

// The beside pane holds a listed note while Notebook navigation keeps its
// own selection. A tab already bound here is focused instead of opened twice.
function splitWith(path: string, current: string, listing: readonly string[]) {
  if (!splitUnavailable.value && selectedPath.value === current && notebook.value?.paths === listing) {
    return openBeside(path);
  }
}

async function openBeside(path: string) {
  const origin = notebook.value;
  if (!origin || !origin.paths.includes(path) || choosing.value || invalidated.value
    || path === selectedPath.value || openingSource.value
    || (besidePath.value !== null && besidePath.value !== path) || besideReading.value) return;
  const session = origin.session;
  const doc = documentFor(path);
  const request = ++besideRequest;
  const isCurrent = () => request === besideRequest && notebook.value?.session === session
    && besidePath.value === path && findDocument(path) === doc;
  besidePath.value = path;
  besideError.value = false;
  focusedPane.value = "beside";
  const focusBeside = () => {
    if (isCurrent() && focusedPane.value === "beside") {
      (besideEditor.value?.field ?? besidePane.value)?.focus();
    }
  };
  if (doc.draft) {
    void checkExternal(doc);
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
    const result = await readNote(session, path, nextReadOrder());
    if (!isCurrent()) return;
    if (result.session !== session || result.path !== path) throw new Error("Unexpected note");
    doc.note = result;
    rememberTab(path);
  } catch (error) {
    if (!isCurrent()) return;
    if (error === "notebook_changed" || error === "inactive_session") await invalidateNotebook();
    else besideError.value = true;
  } finally {
    if (isCurrent()) besideReading.value = false;
  }
}
const editButton = ref<HTMLButtonElement | null>(null);
const primaryRecovery = computed(() => offeredDraft(note.value));
const besideRecovery = computed(() => offeredDraft(besideDocument.value?.note));
const canEdit = computed(() => !props.closeGuardUnavailable && !choosing.value && !reading.value
  && !primaryRecovery.value && !publicationPaused(note.value) && notebook.value?.diagnosticCount === 0 && !!note.value?.revision && editorFormat.value !== null);

const canEditBeside = computed(() => !props.closeGuardUnavailable && !choosing.value && !invalidated.value
  && !besideReading.value && !besideRecovery.value && !publicationPaused(besideDocument.value?.note) && notebook.value?.diagnosticCount === 0
  && !!besideDocument.value?.note?.revision && besideFormat.value !== null);

function offeredDraft(current?: Note | null) {
  return current?.recovery?.status === "ready" ? current.recovery.draft : null;
}

async function recoverLocalDraft(doc: EditorDocument, beside = false) {
  if (props.closeGuardUnavailable || choosing.value || invalidated.value) return;
  focusedPane.value = beside ? "beside" : "primary";
  const request = beside ? besideRequest : readRequest;
  await restoreDraft(doc);
  await nextTick();
  if (request === (beside ? besideRequest : readRequest) && editorInFocus(doc)) {
    (beside ? besideEditor.value : primaryEditor.value)?.focusDraft();
  }
}

async function edit(beside = false) {
  const doc = beside ? besideDocument.value : activeDocument.value;
  const current = doc?.note;
  const format = beside ? besideFormat.value : editorFormat.value;
  if (!doc || !(beside ? canEditBeside.value : canEdit.value) || !current?.revision || !format || doc.draft) return;
  focusedPane.value = beside ? "beside" : "primary";
  if (!beside) sourceMatch.value = null;
  startEdit(doc, current, current.revision, format);
  await nextTick();
  if (editorInFocus(doc)) (beside ? besideEditor.value?.field : editor.value)?.focus();
}

function focusAfterEdit(doc: EditorDocument) {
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

function reopenAfterDiscard(doc: EditorDocument, path: string) {
  if (doc === besideDocument.value) {
    void openBeside(path);
  } else if (doc === activeDocument.value) {
    clearNote();
    const request = readRequest;
    void nextTick(() => {
      if (request === readRequest) reader.value?.focus();
    });
  }
}

function checkVisibleEdits() {
  if (choosing.value || invalidated.value || closePending.value || window.document.visibilityState === "hidden") return;
  if (activeDocument.value && !resultsVisible.value) void checkExternal(activeDocument.value);
  if (besideDocument.value) void checkExternal(besideDocument.value);
}

onMounted(() => {
  window.addEventListener("focus", checkVisibleEdits);
  window.document.addEventListener("visibilitychange", checkVisibleEdits);
  window.addEventListener("pointerdown", usePointerFocus, true);
  window.addEventListener("keydown", useKeyboardFocus, true);
  openButton.value?.focus();
  if (mac) {
    void listen<{ generation: number; redo: boolean }>("markdown-history-menu", ({ payload }) => {
      const { generation, redo } = payload;
      const target = menuTarget.value;
      if (closePending.value || !menuReady.value || generation !== menuGeneration || generation === deliveredGeneration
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
  window.removeEventListener("focus", checkVisibleEdits);
  window.document.removeEventListener("visibilitychange", checkVisibleEdits);
  menuDisposed = true;
  if (menuReady.value) {
    menuReady.value = false;
    publishHistoryMenu(null);
    void Promise.resolve(unlistenMenu?.()).catch(() => {});
  }
  window.removeEventListener("pointerdown", usePointerFocus, true);
  window.removeEventListener("keydown", useKeyboardFocus, true);
});

let chooseRequest = 0;
let readRequest = 0;
let readOrder = 0;

function nextReadOrder() { return ++readOrder; }

const searchView = ref<InstanceType<typeof NotebookSearch> | null>(null);
const searchInput = ref<HTMLInputElement | null>(null);
const searchState = useNotebookSearch({
  session: () => notebook.value?.session,
  navigationBlocked: () => navigationBlocked.value,
  beginRead: () => ++readRequest,
  readRequest: () => readRequest,
  nextReadOrder,
  clearNote,
  prepareSource(path) {
    if (path === besidePath.value) closeSplit(false);
    focusedPane.value = "primary";
  },
  acceptSource: acceptVerifiedNote,
  invalidateNotebook,
  getScroll: () => reader.value?.scrollTop ?? 0,
  setScroll(scroll) { if (reader.value) reader.value.scrollTop = scroll; },
  focusSource(hasLine) {
    if (!hasLine) {
      reader.value?.focus();
      return;
    }
    if (mode.value !== "source") return;
    const target = reader.value?.querySelector<HTMLElement>("[data-source-line]");
    target?.focus({ preventScroll: true });
    target?.scrollIntoView({ block: "center" });
  },
  focusSelectedResult: () => {
    if (!searchView.value?.focusSelectedResult()) searchInput.value?.focus({ preventScroll: true });
  },
});
const { query, search, openingSource, resultsVisible, sourceMatch, resetSearch, cancelSource, leaveResults } = searchState;

function acceptVerifiedNote(reply: Note, view: "read" | "source") {
  if (selectedPath.value !== reply.path && activeDocument.value) {
    activeDocument.value.note = null;
    activeDocument.value.status = "";
  }
  selectedPath.value = reply.path;
  rememberTab(reply.path);
  const doc = documentFor(reply.path);
  doc.note = reply;
  doc.status = "";
  mode.value = view;
}

const navigationBlocked = computed(() => choosing.value || hasDrafts.value || invalidated.value || newNoteOpen.value);

function openNewNote() {
  if (newNoteOpen.value || newNoteUnavailable.value) return;
  newNoteOpen.value = true;
}

async function closeNewNote(uncertain = false) {
  newNoteOpen.value = false;
  if (uncertain) {
    creationUncertain.value = true;
  }
  await nextTick();
  (uncertain ? openButton.value : newNoteButton.value)?.focus();
}

async function acceptNewNote(reply: Note & { paths: string[] }) {
  const current = notebook.value;
  if (!current || current.session !== reply.session || invalidated.value) {
    await closeNewNote();
    return;
  }
  if (activeDocument.value?.draft) rememberSelection(activeDocument.value, editor.value);
  clearNote();
  leaveResults();
  notebook.value = { ...current, paths: reply.paths };
  acceptVerifiedNote(reply, "read");
  newNoteOpen.value = false;
  if (offeredDraft(reply)) {
    // A recreated path can have a draft from the previous file at that path.
    // Leave the recovery offer visible and reachable after the dialog closes.
    focusedPane.value = "primary";
    await nextTick();
    if (note.value === reply) reader.value?.focus({ preventScroll: true });
    return;
  }
  await edit();
}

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

async function invalidateNotebook() {
  invalidated.value = true;
  ++readRequest;
  resetSearch();
  ++besideRequest;
  besideReading.value = false;
  if (!besideDocument.value?.draft) resetBeside();
  invalidateDocuments();
  tabs.value = tabs.value.filter(path => findDocument(path));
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

function clearNote() {
  const doc = activeDocument.value;
  if (doc && !doc.draft) {
    doc.note = null;
    doc.status = "";
  }
  ++readRequest;
  cancelSource();
  selectedPath.value = null;
  mode.value = "read";
  reading.value = false;
  noteError.value = "";
}

async function showFolder(origin: Notebook, target: FolderNavigation) {
  if (notebook.value?.session !== origin.session || choosing.value || draft.value) return;
  const selection = selectedPath.value;
  let path: string | null;
  if (target.kind === "containing-folder") {
    if (selection === null || invalidated.value) return;
    path = selection.slice(0, Math.max(0, selection.lastIndexOf("/")));
  } else if (target.kind === "up") {
    const currentPath = folderPath.value;
    const parent = currentPath === null ? undefined : folders.value.get(currentPath)?.parent;
    if (parent === undefined) return;
    path = parent;
  } else {
    path = target.path;
  }
  if (path !== null && !folders.value.has(path)) return;
  folderPath.value = path;
  await nextTick();
  if (notebook.value?.session === origin.session && folderPath.value === path && !choosing.value && !draft.value
    && (target.kind !== "containing-folder" || (selectedPath.value === selection && !invalidated.value))) {
    sidebar.value?.focusLocation();
  }
}

async function choose() {
  if (choosing.value || hasDrafts.value) return;
  const request = ++chooseRequest;
  choosing.value = true;
  retireRecoveryOffers();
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
    creationUncertain.value = false;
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
        if (!opened || !sidebar.value?.focusFirstNote()) openButton.value?.focus({ preventScroll: true });
      }
    }
  }
}

async function open(path: string, fromTab = false) {
  const session = notebook.value?.session;
  if (choosing.value || composing.value || session === undefined
    || (invalidated.value && !findDocument(path)?.draft)) return;
  if (path === besidePath.value) {
    focusedPane.value = "beside";
    if (besideDocument.value) void checkExternal(besideDocument.value);
    const field = besideEditor.value?.field;
    if (field) field.focus({ preventScroll: true });
    else besidePane.value?.focus();
    return;
  }
  focusedPane.value = "primary";
  const doc = documentFor(path);
  const focusDraft = fromTab && besidePath.value !== null;
  if (draft.value && selectedPath.value === path) {
    void checkExternal(doc);
    if (focusDraft) editor.value?.focus({ preventScroll: true });
    return;
  }
  const origin = activeDocument.value;
  if (origin?.draft) {
    rememberSelection(origin, editor.value);
  }

  const request = ++readRequest;
  const isCurrent = () => request === readRequest && notebook.value?.session === session;
  leaveResults();
  selectedPath.value = path;
  mode.value = "read";
  if (reader.value) reader.value.scrollTop = 0;
  noteError.value = "";
  if (doc.draft) {
    void checkExternal(doc);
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
    const result = await readNote(session, path, nextReadOrder());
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
  <p v-if="closeError" class="close-recovery" role="status">{{ closeError }}
    <button v-if="canCancelClose" class="control" type="button" @click="cancelClose">Retry close cancellation</button>
  </p>
  <header v-if="notebook" :inert="closePending" class="toolbar" @focusin="focusedPane = null" :class="{ 'keyboard-focus': keyboardFocus }">
    <h1>RuneKnowledge</h1>
    <InkSettings :disabled="closePending" />
    <p class="picker-status muted" role="status">{{ choosing ? 'Opening Notebook…' : '' }}</p>
    <button ref="newNoteButton" class="control" type="button" :disabled="newNoteUnavailable"
      @click="openNewNote">New Note</button>
    <button ref="openButton" class="control" :class="{ 'is-pending': choosing }" type="button"
      :aria-disabled="choosing || hasDrafts" :disabled="hasDrafts" @click="choose">Open Notebook</button>
  </header>
  <section v-if="sketchNotices.length" :inert="closePending" class="sketch-notices" aria-label="Ink publication notices"
    @focusin="focusedPane = null">
    <div v-for="(notice, index) in sketchNotices" :key="notice.id">
      <template v-if="'reference' in notice">
        <p role="status">Ink added to disk for {{ notice.path }} in {{ notice.notebookLabel }}. Copy the reference to insert it in that note.</p>
        <input type="text" readonly :value="notice.reference" :aria-label="'Ink reference for ' + notice.path"
          @focus="($event.target as HTMLInputElement).select()" />
      </template>
      <p v-else role="status">{{ notice.path }} in {{ notice.notebookLabel }}. {{ notice.message }}</p>
      <button class="control" type="button" @click="sketchNotices.splice(index, 1)">Dismiss</button>
    </div>
  </section>
  <main :inert="closePending" @focusin="focusedPane = null" :class="{ 'has-notebook': notebook, 'keyboard-focus': keyboardFocus }">
    <p v-if="creationUncertain" role="alert">Note creation could not be confirmed. Reopen the Notebook and check the destination before creating another note.</p>
    <div v-if="!notebook" class="welcome">
      <h1>RuneKnowledge</h1>
      <InkSettings :disabled="closePending" />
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
      :class="{ 'sidebar-dragging': sidebarDragging }"
      :style="sidebarWidth === null ? undefined : { '--sidebar-width': sidebarWidth + 'px' }">
      <NotebookSidebar ref="sidebar" :notebook="notebook" :folders="folders" :folder-path="folderPath"
        :selected-path="selectedPath" :has-draft="!!draft" :note-switch-hint="noteSwitchHint"
        :choosing="choosing" :composing="composing" :invalidated="invalidated"
        :open="open" :navigate-folder="showFolder" :resize="resize" />
      <section ref="reader" class="reading-pane" tabindex="0" aria-label="Note contents">
        <div class="reading-column" :class="{ 'wide-reading': draft || besidePath !== null }">
          <nav v-if="tabs.length" class="open-notes" aria-label="Open notes">
            <div v-for="path in tabs" :key="path" class="open-note">
              <button class="control" type="button" :disabled="choosing || composing"
                :aria-current="(focusedPane === 'beside' ? besidePath : selectedPath) === path ? 'true' : undefined"
                :aria-label="'Switch to ' + path" :aria-description="documentStatus(findDocument(path)) || undefined"
                @click="open(path, true)"><bdi class="path-label">{{ path }}</bdi><span v-if="documentStatus(findDocument(path))" class="muted"> · {{ documentStatus(findDocument(path)) }}</span></button>
              <button class="control" type="button" :disabled="choosing || composing || !!findDocument(path)?.draft"
                :aria-label="'Close tab ' + path" @click="closeTab(path)">×</button>
            </div>
          </nav>
          <p v-if="closeBlocked" role="status">{{ closeHint(focusedPane === 'beside' ? besideDocument : activeDocument) }}</p>
          <form class="notebook-search" @submit.prevent="search(query)">
            <label for="notebook-search">Search this Notebook</label>
            <input id="notebook-search" ref="searchInput" :value="query" type="search"
              @input="query = ($event.target as HTMLInputElement).value"
              :disabled="navigationBlocked" autocomplete="off" />
            <button class="control" type="submit" :disabled="navigationBlocked">Search</button>
          </form>
          <div :class="{ 'note-split': besidePath !== null }">
          <div class="active-note" :role="besidePath !== null && selectedPath !== null ? 'region' : undefined"
            :aria-label="besidePath !== null ? selectedPath ?? undefined : undefined" @focusin.stop="focusedPane = 'primary'"
            @focusout="leavePane($event, primaryEditor)">
          <NotebookSearch ref="searchView" :state="searchState" :navigation-blocked="navigationBlocked" />
          <template v-if="!resultsVisible">
            <NoteHeading v-if="selectedPath !== null" :path="selectedPath" :notebook-label="notebook.label">
              <span v-if="documentStatus(activeDocument)" class="muted" role="status">{{ documentStatus(activeDocument) }}</span>
              <NoteActions v-if="note || draft" :key="selectedPath" :path="selectedPath" :paths="notebook.paths"
                :disabled="splitUnavailable" :split="splitWith" />
            </NoteHeading>
            <p v-if="saveStatus" role="status">{{ saveStatus }}</p>
            <RetainedRecovery v-if="draft && external" id="primary-edit-retained" :note="external"
              :blocked="choosing || !!activeDocument?.recovering" @refresh="primaryBinding?.recover()"
              @invalidate="origin => !choosing && origin === external && invalidateNotebook()" />
            <p v-if="activeDocument && checkpointStatus(activeDocument)" class="muted" role="status">{{ checkpointStatus(activeDocument) }}</p>
            <button v-if="primaryCheckpointRetry" class="control" type="button"
              v-on="{ click: primaryCheckpointRetry }">Retry local draft</button>
            <DraftEditor v-if="draft && primaryBinding && activeDocument" :key="primaryBinding.key"
              ref="primaryEditor" id="source-draft" :ink-host="inkHost" :activate-pane="() => focusedPane = 'primary'" :binding="primaryBinding" :report-sketch="reportSketch" :notebook-label="notebook.label"
              :draft="draft" :source="source" :external="activeDocument.observed ?? external" :dirty="dirty"
              :saving="activeDocument.saving" :recovering="activeDocument.recovering" @refresh="checkExternal(activeDocument, true)" />
            <p v-else-if="reading" role="status">Reading note…</p>
            <div v-else-if="noteError" role="alert">
              <p>{{ noteError }} You can retry or reopen the Notebook.</p>
              <button v-if="selectedPath !== null" class="control" type="button"
                :aria-disabled="choosing || !!draft" :disabled="!!draft" @click="retry(selectedPath)">Retry note</button>
            </div>
            <template v-else-if="note && activeDocument">
              <RetainedRecovery :key="note.session + ':' + selectedPath" id="primary-retained" :note="note"
                :blocked="choosing" @refresh="open(note.path)"
                @invalidate="origin => !choosing && origin === note && invalidateNotebook()" />
              <DraftRecovery v-if="primaryRecovery" :matches-base="primaryRecovery.matchesBase" :busy="activeDocument.recovering || choosing"
                :can-recover="!closeGuardUnavailable" @recover="recoverLocalDraft(activeDocument)"
                @discard="discardRecovery(activeDocument)" />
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
              <NoteReader :content="note.content" :mode="mode" :line="sourceMatch?.line" :phrase="sourceMatch?.phrase"
                ink-id="primary-read-ink" :ink-host="inkHost" :ink-target="noteInkTarget(note)" />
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
            class="beside-note" tabindex="0" :aria-label="besidePath" @focusin.stop="focusedPane = 'beside'"
            @focusout="leavePane($event, besideEditor)">
            <NoteHeading :path="besidePath" :notebook-label="notebook.label">
              <span v-if="documentStatus(besideDocument)" class="muted" role="status">{{ documentStatus(besideDocument) }}</span>
            </NoteHeading>
            <div class="modes">
              <button type="button" class="control" :disabled="besideDocument?.composing" @click="closeSplit()">Close split</button>
              <button v-if="canEditBeside && !besideDocument?.draft" type="button" class="control"
                ref="besideEditButton" @click="edit(true)">Edit Source</button>
            </div>
            <p v-if="besideDocument?.status" role="status">{{ besideDocument.status }}</p>
            <RetainedRecovery v-if="besideDocument?.draft && besideDocument.external"
              id="beside-edit-retained" :note="besideDocument.external"
              :blocked="choosing || besideDocument.recovering" @refresh="besideBinding?.recover()"
              @invalidate="origin => !choosing && origin === besideDocument?.external && invalidateNotebook()" />
            <p v-if="besideDocument && checkpointStatus(besideDocument)" class="muted" role="status">{{ checkpointStatus(besideDocument) }}</p>
            <button v-if="besideCheckpointRetry" class="control" type="button"
              v-on="{ click: besideCheckpointRetry }">Retry local draft</button>
            <DraftEditor v-if="besideDocument?.draft && besideBinding" :key="besideBinding.key"
              ref="besideEditor" id="beside-source-draft" :ink-host="inkHost" :activate-pane="() => focusedPane = 'beside'" :binding="besideBinding" :report-sketch="reportSketch" :notebook-label="notebook.label"
              :draft="besideDocument.draft" :source="draftSource(besideDocument)" :external="besideDocument.observed ?? besideDocument.external"
              :saving="besideDocument.saving" :recovering="besideDocument.recovering"
              :dirty="isDirty(besideDocument)" @refresh="checkExternal(besideDocument, true)" />
            <p v-else-if="besideReading" role="status">Reading note…</p>
            <div v-else-if="besideError" role="alert">
              <p>Could not read this note.</p>
              <button type="button" class="control" @click="openBeside(besidePath)">Retry beside note</button>
            </div>
            <template v-else-if="besideDocument?.note">
              <RetainedRecovery id="beside-retained" :note="besideDocument.note" :blocked="choosing"
                @refresh="openBeside(besidePath)"
                @invalidate="origin => !choosing && origin === besideDocument?.note && invalidateNotebook()" />
              <DraftRecovery v-if="besideRecovery" :matches-base="besideRecovery.matchesBase" :busy="besideDocument.recovering || choosing"
                :can-recover="!closeGuardUnavailable" @recover="recoverLocalDraft(besideDocument, true)"
                @discard="discardRecovery(besideDocument)" />
              <p v-if="!canEditBeside" class="muted">This view is read-only.</p>
              <NoteReader :content="besideDocument.note.content" mode="read" ink-id="beside-read-ink"
                :ink-host="inkHost" :ink-target="noteInkTarget(besideDocument.note)" />
            </template>
          </section>
          </div>
        </div>
      </section>
    </div>
    <div ref="inkHost" class="ink-host" />
  </main>
  <NewNoteDialog v-if="newNoteOpen && notebook" :session="notebook.session" :folder="folderPath ?? ''"
    :next-order="nextReadOrder" :inert="closePending" @close="closeNewNote" @created="acceptNewNote" />
</template>
