<script setup lang="ts">
import { computed, nextTick, onMounted, ref, shallowRef } from "vue";
import NoteReader from "./NoteReader.vue";
import { pathGroups } from "./reader";
import { chooseNotebook, readNote, type Note, type Notebook } from "./notebook";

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
const groups = computed(() => pathGroups(notebook.value?.paths ?? []));
const breadcrumbs = computed(() => selectedPath.value?.split("/") ?? []);

onMounted(() => openButton.value?.focus());

let chooseRequest = 0;
let readRequest = 0;

function clearNote() {
  ++readRequest;
  note.value = null;
  selectedPath.value = null;
  mode.value = "read";
  reading.value = false;
  noteError.value = "";
}

async function choose() {
  if (choosing.value) return;
  const request = ++chooseRequest;
  choosing.value = true;
  let opened = false;

  try {
    const selection = await chooseNotebook();
    if (request !== chooseRequest || selection === null) return;
    clearNote();
    notebook.value = selection;
    notebookError.value = null;
    opened = true;
  } catch (error) {
    if (request !== chooseRequest) return;
    clearNote();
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
  if (choosing.value || session === undefined) return;

  const request = ++readRequest;
  const isCurrent = () => request === readRequest && notebook.value?.session === session;
  selectedPath.value = path;
  mode.value = "read";
  if (reader.value) reader.value.scrollTop = 0;
  reading.value = true;
  note.value = null;
  noteError.value = "";

  try {
    const result = await readNote(session, path);
    if (!isCurrent()) return;
    if (result.session === session && result.path === path) {
      note.value = result;
    } else {
      noteError.value = "Could not read this note.";
    }
  } catch (error) {
    if (!isCurrent()) return;
    if (error === "notebook_changed" || error === "inactive_session") {
      clearNote();
      notebook.value = null;
      notebookError.value = "unavailable";
      const invalidation = readRequest;
      await nextTick();
      if (!choosing.value && invalidation === readRequest) openButton.value?.focus();
    } else {
      noteError.value = "Could not read this note.";
    }
  } finally {
    if (isCurrent()) reading.value = false;
  }
}
function retry(path: string) {
  if (choosing.value) return;
  reader.value?.focus({ preventScroll: true });
  return open(path);
}

async function setMode(value: "read" | "source", event: MouseEvent) {
  if (choosing.value || mode.value === value) return;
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
    <button ref="openButton" class="control" type="button" :aria-disabled="choosing" @click="choose">Open Notebook</button>
  </header>
  <main :class="{ 'has-notebook': notebook }">
    <div v-if="!notebook" class="welcome">
      <h1>RuneKnowledge</h1>
      <div v-if="notebookError" role="alert">
        <h2>{{ notebookError === 'open' ? 'Could not open this Notebook' : 'Notebook unavailable' }}</h2>
        <p>{{ notebookError === 'open' ? 'Choose a readable folder to try again.' : 'Open the folder again to refresh its notes.' }}</p>
      </div>
      <p v-else>Open a folder of Markdown notes. Your files stay where they are.</p>
      <button ref="openButton" class="primary" type="button" :aria-disabled="choosing" @click="choose">Open Notebook</button>
      <p class="muted" role="status">{{ choosing ? 'Opening Notebook…' : 'Read-only · Works offline' }}</p>
    </div>
    <div v-else :key="notebook.session" class="notebook">
      <nav ref="notesNav" :aria-label="'Notes in ' + notebook.label">
        <h2 class="path-label"><bdi>{{ notebook.label }}</bdi></h2>
        <p v-if="notebook.diagnosticCount" class="warning" role="status">
          <strong>Partial inspection.</strong> Entries skipped: {{ notebook.diagnosticCount }}.
        </p>
        <template v-for="group in groups" :key="group.notes[0]?.path">
          <h3 class="group-label path-label"><bdi v-if="group.parent">{{ group.parent }}/</bdi><span v-else>Notebook root</span></h3>
          <ul class="note-list" role="list">
            <li v-for="entry in group.notes" :key="entry.path">
              <button type="button" :aria-current="selectedPath === entry.path ? 'true' : undefined"
                :aria-label="entry.path" :aria-disabled="choosing" @click="open(entry.path)">
                <bdi class="path-label">{{ entry.name }}</bdi>
              </button>
            </li>
          </ul>
        </template>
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
          <p v-if="reading" role="status">Reading note…</p>
          <div v-else-if="noteError" role="alert">
            <p>{{ noteError }} You can retry or reopen the Notebook.</p>
            <button v-if="selectedPath !== null" class="control" type="button"
              :aria-disabled="choosing" @click="retry(selectedPath)">Retry note</button>
          </div>
          <template v-else-if="note">
            <div class="modes" role="group" aria-label="Note view">
              <button class="control" type="button" :aria-pressed="mode === 'read'" :aria-disabled="choosing"
                @click="setMode('read', $event)">Read</button>
              <button class="control" type="button" :aria-pressed="mode === 'source'" :aria-disabled="choosing"
                @click="setMode('source', $event)">Source</button>
            </div>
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
