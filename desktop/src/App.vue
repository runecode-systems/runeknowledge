<script setup lang="ts">
import { ref, shallowRef } from "vue";
import { chooseNotebook, readNote, type Note, type Notebook } from "./notebook";

const notebook = shallowRef<Notebook | null>(null);
const note = shallowRef<Note | null>(null);
const choosing = ref(false);
const selectedPath = ref<string | null>(null);
const reading = ref(false);
const notebookError = ref("");
const noteError = ref("");
let chooseRequest = 0;
let readRequest = 0;

function clearNote() {
  ++readRequest;
  note.value = null;
  selectedPath.value = null;
  reading.value = false;
  noteError.value = "";
}

async function choose() {
  if (choosing.value) return;
  const request = ++chooseRequest;
  choosing.value = true;

  try {
    const selection = await chooseNotebook();
    if (request !== chooseRequest || selection === null) return;
    clearNote();
    notebook.value = selection;
    notebookError.value = "";
  } catch {
    if (request !== chooseRequest) return;
    clearNote();
    notebook.value = null;
    notebookError.value = "Could not open this Notebook. Choose a folder to try again.";
  } finally {
    if (request === chooseRequest) choosing.value = false;
  }
}

async function open(path: string) {
  const session = notebook.value?.session;
  if (choosing.value || session === undefined) return;

  const request = ++readRequest;
  const isCurrent = () => request === readRequest && notebook.value?.session === session;
  selectedPath.value = path;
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
      notebookError.value = "This Notebook is no longer available. Choose it again to refresh the list.";
    } else {
      noteError.value = "Could not read this note. Choose the Notebook again to refresh the list.";
    }
  } finally {
    if (isCurrent()) reading.value = false;
  }
}
</script>

<template>
  <header class="toolbar">
    <h1>RuneKnowledge</h1>
    <button type="button" :aria-disabled="choosing" @click="choose">Choose Notebook</button>
  </header>
  <main>
    <p v-if="choosing" class="message" role="status">Waiting for a folder or loading its notes…</p>
    <p v-else-if="notebookError" class="message" role="alert">{{ notebookError }}</p>
    <p v-else-if="!notebook" class="message">Choose a folder to browse its Markdown notes.</p>
    <div v-else class="notebook">
      <nav :aria-label="'Notes in ' + notebook.label">
        <h2>{{ notebook.label }}</h2>
        <p v-if="notebook.diagnosticCount" class="warning" role="status">
          Entries skipped during inspection: {{ notebook.diagnosticCount }}.
        </p>
        <p v-if="!notebook.paths.length">No readable Markdown notes found.</p>
        <ul v-else>
          <li v-for="path in notebook.paths" :key="path">
            <button type="button" :aria-current="selectedPath === path ? 'true' : undefined" @click="open(path)">
              {{ path }}
            </button>
          </li>
        </ul>
      </nav>
      <section aria-label="Note contents">
        <h2 v-if="selectedPath">{{ selectedPath }}</h2>
        <p v-if="reading" role="status">Reading note…</p>
        <p v-else-if="noteError" role="alert">{{ noteError }}</p>
        <pre v-else-if="note" :key="note.path" tabindex="0" aria-label="Markdown source">{{ note.content }}</pre>
        <p v-else-if="notebook.paths.length">Select a note to read its Markdown.</p>
      </section>
    </div>
  </main>
</template>
