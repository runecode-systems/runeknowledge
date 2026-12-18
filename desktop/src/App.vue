<script setup lang="ts">
import { computed, nextTick, onMounted, ref, shallowRef } from "vue";
import NoteReader from "./NoteReader.vue";
import { notebookFolders, pathGroups } from "./reader";
import { chooseNotebook, readNote, saveNote, type Note, type Notebook } from "./notebook";

import { editableSource, exactSource } from "./source-edit";

const props = defineProps<{ closeGuardUnavailable?: boolean }>();
const notebook = shallowRef<Notebook | null>(null);
const note = shallowRef<Note | null>(null);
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

interface Draft {
  session: string;
  path: string;
  revision: string;
  original: string;
  format: NonNullable<ReturnType<typeof editableSource>>;
  submitted?: string;
  result?: "stale" | "unknown" | "durability" | "committed" | "invalidated";
}

const draft = shallowRef<Draft | null>(null);
const draftText = ref("");
const editor = ref<HTMLTextAreaElement | null>(null);
const composing = ref(false);
const saving = ref(false);
const recovering = ref(false);
const external = shallowRef<Note | null>(null);
const saveStatus = ref("");
const closeBlocked = ref(false);
const editButton = ref<HTMLButtonElement | null>(null);
const editorFormat = computed(() => note.value ? editableSource(note.value.content) : null);
const source = computed(() => draft.value ? exactSource(draft.value.format, draftText.value) : null);
const dirty = computed(() => draft.value !== null && source.value !== draft.value.original);
const noteSwitchHint = computed(() => {
  if (draft.value?.result) return "Copy any draft text you want to keep, then discard changes to switch notes.";
  if (!dirty.value && !composing.value) return "Cancel editing to switch notes.";
  return "Save or discard changes to switch notes.";
});
const closeHint = computed(() => {
  if (draft.value?.result === "invalidated") return "Copy any draft text you want to keep, then discard your draft before closing.";
  if (draft.value?.result) return "Reread the original note or discard your draft before closing.";
  return "Finish saving or discard your draft before closing.";
});
const canEdit = computed(() => !props.closeGuardUnavailable && !choosing.value && !reading.value
  && notebook.value?.diagnosticCount === 0 && !!note.value?.revision && editorFormat.value !== null);

function protectClose() {
  if (!draft.value?.result && !dirty.value && !saving.value && !recovering.value && !composing.value) return false;
  closeBlocked.value = true;
  return true;
}

defineExpose({ protectClose });

async function edit() {
  const current = note.value;
  const format = editorFormat.value;
  if (!canEdit.value || !current?.revision || !format || draft.value) return;
  draft.value = { session: current.session, path: current.path, revision: current.revision,
    original: current.content, format };
  draftText.value = format.text;
  external.value = null;
  saveStatus.value = "";
  await nextTick();
  editor.value?.focus();
}

function changeSource(event: Event) {
  if (!draft.value || saving.value || recovering.value) return;
  draftText.value = (event.target as HTMLTextAreaElement).value;
}

function startComposition() {
  if (draft.value && !saving.value && !recovering.value) composing.value = true;
}

function endComposition(event: CompositionEvent) {
  changeSource(event);
  composing.value = false;
}

function finishEdit(message: string) {
  draft.value = null;
  draftText.value = "";
  external.value = null;
  composing.value = false;
  closeBlocked.value = false;
  saveStatus.value = message;
  void nextTick(() => {
    if (notebook.value && !draft.value) (editButton.value ?? reader.value)?.focus();
  });
}

function discard() {
  if (!draft.value || saving.value || recovering.value) return;
  const invalidated = draft.value.result === "invalidated";
  if (!invalidated) {
    if (external.value) note.value = external.value;
    else if (draft.value.result) clearNote();
  }
  finishEdit("");
  if (invalidated) return invalidateNotebook();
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

async function save() {
  const current = draft.value;
  if (!current || current.result || saving.value || recovering.value || composing.value) return;
  if (source.value === null) {
    saveStatus.value = "The draft contains an incomplete Unicode character. Correct it before saving.";
    return;
  }
  const { session, path, revision } = current;
  const submitted = source.value;
  saving.value = true;
  saveStatus.value = "Saving…";
  let outcome;
  try {
    const reply = await awaitAcknowledgement(saveNote({ session, path, revision, source: submitted }));
    if (reply.session === session && reply.path === path && reply.revision === revision) {
      outcome = reply.outcome;
    }
  } catch {
    // A lost acknowledgement does not establish whether rename occurred.
  } finally {
    saving.value = false;
  }
  if (outcome === "unchanged") {
    finishEdit("Unchanged.");
    return;
  }
  if (outcome === "busy" || outcome === "precommit_failure") {
    saveStatus.value = outcome === "busy" ? "Notebook is busy. Try Save again."
      : "Save failed before replacing the file. Try Save again.";
    return;
  }
  const result = outcome === "committed" ? "committed"
    : outcome === "committed_durability_unconfirmed" ? "durability"
    : outcome === "invalidated" ? "invalidated"
    : outcome === "stale" ? "stale" : "unknown";
  draft.value = { ...current, submitted, result };
  saveStatus.value = result === "durability" ? "Replacement occurred. Durability is unconfirmed. Reread the file."
    : result === "invalidated" ? "Notebook unavailable. You can copy your draft."
    : result === "stale" ? "The original note changed. Reread it to compare with your draft."
    : result === "committed" ? "Saved. Refreshing the note…"
    : "The save outcome is unknown. Reread the original note before retrying.";
  if (result === "committed") await recover();
}

async function recover() {
  const current = draft.value;
  if (!current?.result || current.result === "invalidated" || saving.value || recovering.value || composing.value) return;
  const { session, path, revision, original, submitted, result } = current;
  const warning = result === "durability" ? "Durability is unconfirmed. " : "";
  recovering.value = true;
  try {
    const latest = await awaitAcknowledgement(readNote(session, path, ++readOrder, revision));
    if (latest.session !== session || latest.path !== path) throw new Error("Unexpected note");
    external.value = latest;
    if (result !== "stale" && latest.content === submitted && source.value === submitted) {
      note.value = latest;
      finishEdit(warning + (result === "committed" ? "Saved." : "The intended content is present on disk."));
    } else if ((result === "unknown" || result === "durability") && latest.content === original
      && latest.sameBase && latest.revision) {
      draft.value = { ...current, revision: latest.revision, submitted: undefined, result: undefined };
      external.value = null;
      saveStatus.value = warning + "The original note is still present. You can retry Save.";
    } else {
      saveStatus.value = warning + "Review the current on-disk source alongside your draft.";
    }
  } catch (error) {
    external.value = null;
    saveStatus.value = warning + (error === "picker_busy" ? "Notebook is busy. Reread again when it is ready."
      : result === "committed" ? "Saved, but the note could not be refreshed."
      : "Could not reread the original note. Your draft is still available.");
    if (error === "notebook_changed" || error === "inactive_session") {
      draft.value = { ...current, result: "invalidated" };
    }
  } finally {
    recovering.value = false;
  }
}

onMounted(() => openButton.value?.focus());

let chooseRequest = 0;
let readRequest = 0;
let readOrder = 0;

function clearNote() {
  ++readRequest;
  note.value = null;
  selectedPath.value = null;
  mode.value = "read";
  reading.value = false;
  noteError.value = "";
  saveStatus.value = "";
}

async function invalidateNotebook() {
  clearNote();
  folderPath.value = null;
  notebook.value = null;
  notebookError.value = "unavailable";
  const invalidation = readRequest;
  await nextTick();
  if (!choosing.value && invalidation === readRequest) openButton.value?.focus();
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
  if (choosing.value || draft.value) return;
  const request = ++chooseRequest;
  choosing.value = true;
  let opened = false;

  try {
    const selection = await chooseNotebook();
    if (request !== chooseRequest || selection === null) return;
    clearNote();
    folderPath.value = null;
    notebook.value = selection;
    readOrder = 0;
    notebookError.value = null;
    opened = true;
  } catch (error) {
    if (request !== chooseRequest) return;
    clearNote();
    folderPath.value = null;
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

async function open(path: string) {
  const session = notebook.value?.session;
  if (choosing.value || draft.value || session === undefined) return;

  const request = ++readRequest;
  const isCurrent = () => request === readRequest && notebook.value?.session === session;
  selectedPath.value = path;
  mode.value = "read";
  if (reader.value) reader.value.scrollTop = 0;
  reading.value = true;
  saveStatus.value = "";
  note.value = null;
  noteError.value = "";

  try {
    const result = await readNote(session, path, ++readOrder);
    if (!isCurrent()) return;
    if (result.session === session && result.path === path) {
      note.value = result;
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
  <header v-if="notebook" class="toolbar">
    <h1>RuneKnowledge</h1>
    <p class="picker-status muted" role="status">{{ choosing ? 'Opening Notebook…' : '' }}</p>
    <button ref="openButton" class="control" :class="{ 'is-pending': choosing }" type="button"
      :aria-disabled="choosing || !!draft" :disabled="!!draft" @click="choose">Open Notebook</button>
  </header>
  <main :class="{ 'has-notebook': notebook }">
    <div v-if="!notebook" class="welcome">
      <h1>RuneKnowledge</h1>
      <div v-if="notebookError" role="alert">
        <h2>{{ notebookError === 'open' ? 'Could not open this Notebook' : 'Notebook unavailable' }}</h2>
        <p>{{ notebookError === 'open' ? 'Choose a readable folder to try again.' : 'Open the folder again to refresh its notes.' }}</p>
      </div>
      <p v-else>Open a folder of Markdown notes. Your files stay where they are.</p>
      <button ref="openButton" class="primary" :class="{ 'is-pending': choosing }" type="button"
        :aria-disabled="choosing || !!draft" :disabled="!!draft" @click="choose">Open Notebook</button>
      <p class="muted" role="status">{{ choosing ? 'Opening Notebook…' : 'Works offline' }}</p>
    </div>
    <div v-else :key="notebook.session" class="notebook">
      <nav :aria-label="'Notes in ' + notebook.label"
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
          <button v-if="selectedPath !== null" type="button" class="control"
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
                  :aria-label="entry.path" :aria-disabled="choosing || !!draft" :disabled="!!draft" @click="open(entry.path)">
                  <bdi class="path-label">{{ entry.name }}</bdi>
                </button>
              </li>
            </ul>
          </template>
        </div>
      </nav>
      <section ref="reader" class="reading-pane" tabindex="0" aria-label="Note contents">
        <div class="reading-column">
          <template v-if="selectedPath !== null">
            <ol class="breadcrumbs" aria-label="Containing folders" role="list">
              <li class="path-label"><bdi>{{ notebook.label }}</bdi></li>
              <li v-for="(part, index) in breadcrumbs.slice(0, -1)" :key="index" class="path-label">
                <span aria-hidden="true">/</span> <bdi>{{ part }}</bdi>
              </li>
            </ol>
            <h2 class="note-title path-label"><bdi>{{ breadcrumbs.at(-1) }}</bdi></h2>
          </template>
          <p v-if="closeBlocked" role="status">{{ closeHint }}</p>
          <p v-if="saveStatus" role="status">{{ saveStatus }}</p>
          <div v-if="draft" class="source-editor">
            <label for="source-draft">Markdown source</label>
            <textarea id="source-draft" ref="editor" :value="draftText"
              :readonly="saving || recovering" spellcheck="false" autocapitalize="off" autocomplete="off"
              @input="changeSource" @compositionstart="startComposition" @compositionend="endComposition" />
            <div class="modes">
              <button class="primary" :class="{ 'is-pending': saving }" type="button"
                :disabled="saving || recovering || composing || !!draft.result"
                @click="save">Save</button>
              <button v-if="draft.result && draft.result !== 'invalidated'" class="control"
                :class="{ 'is-pending': recovering }" type="button"
                :disabled="recovering || composing" @click="recover">Reread original note</button>
              <button class="control" type="button" :disabled="saving || recovering" @click="discard">
                {{ draft.result || dirty || composing ? 'Discard changes' : 'Cancel' }}
              </button>
            </div>
            <div v-if="external">
              <h3>Current on-disk source</h3>
              <NoteReader :content="external.content" mode="source" />
            </div>
          </div>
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
              <button v-if="canEdit" ref="editButton" class="control" type="button" @click="edit">Edit Source</button>
            </div>
            <p v-if="closeGuardUnavailable" class="muted">Editing is unavailable because the window close guard could not start.</p>
            <p v-else-if="notebook.diagnosticCount" class="muted">Editing requires a complete Notebook inspection.</p>
            <p v-else-if="!editorFormat" class="muted">Mixed line endings or standalone carriage returns require an external editor.</p>
            <NoteReader :content="note.content" :mode="mode" />
          </template>
          <template v-else-if="!notebook.paths.length">
            <h2>{{ notebook.diagnosticCount ? 'No readable notes found' : 'No Markdown notes found' }}</h2>
            <p class="muted">{{ notebook.diagnosticCount
              ? 'Check the folder and reopen it, or choose another Notebook.'
              : 'Open a folder containing .md files to read them here.' }}</p>
          </template>
          <p v-else class="muted">Select a note to read it.</p>
        </div>
      </section>
    </div>
  </main>
</template>
