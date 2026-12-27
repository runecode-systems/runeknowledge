<script setup lang="ts">
import { computed, ref } from "vue";
import type { Notebook } from "./notebook";
import { pathGroups, type FolderNavigation, type notebookFolders } from "./reader";
import type { useSidebarResize } from "./useSidebarResize";

const props = defineProps<{
  notebook: Notebook;
  folders: ReturnType<typeof notebookFolders>;
  folderPath: string | null;
  selectedPath: string | null;
  hasDraft: boolean;
  noteSwitchHint: string;
  choosing: boolean;
  composing: boolean;
  invalidated: boolean;
  open: (path: string) => Promise<void>;
  navigateFolder: (origin: Notebook, target: FolderNavigation) => Promise<void>;
  resize: ReturnType<typeof useSidebarResize>;
}>();

const {
  stacked, sidebarCurrent, sidebarMin, sidebarMax,
  resizeSidebarWithKey, startSidebarDrag, moveSidebarDrag, stopSidebarDrag, useKeyboardFocus,
} = props.resize;
const notesNav = ref<HTMLElement | null>(null);
const locationHeading = ref<HTMLElement | null>(null);
const noteButtons = new Map<string, HTMLButtonElement>();
const groups = computed(() => pathGroups(props.notebook.paths));
const folder = computed(() => props.folderPath === null ? undefined : props.folders.get(props.folderPath));
const visibleGroups = computed(() => folder.value
  ? [{ parent: props.folderPath, notes: folder.value.notes }]
  : groups.value);
const visibleNotePaths = computed(() => visibleGroups.value.flatMap(group => group.notes.map(note => note.path)));

// The shell keys this sidebar by session. Retained handlers belong to this Notebook.
const origin = props.notebook;

function showFolder(path: string | null) {
  return props.navigateFolder(origin, { kind: "folder", path });
}

function goUp() {
  return props.navigateFolder(origin, { kind: "up" });
}

function revealContainingFolder() {
  return props.navigateFolder(origin, { kind: "containing-folder" });
}

function focusFirstNote() {
  const button = notesNav.value?.querySelector<HTMLButtonElement>("button");
  button?.focus();
  return !!button;
}

function focusLocation() { locationHeading.value?.focus(); }

function setNoteButton(path: string, button: HTMLButtonElement | null) {
  if (button) noteButtons.set(path, button);
  else noteButtons.delete(path);
}

function moveNoteFocus(event: KeyboardEvent, path: string) {
  if (event.defaultPrevented || event.isComposing || event.keyCode === 229
    || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey
    || props.choosing || props.composing || props.invalidated) return;

  // A retained event handler must still belong to the currently mounted button.
  const button = noteButtons.get(path);
  if (!button?.isConnected || button !== event.currentTarget) return;
  const paths = visibleNotePaths.value;
  const index = paths.indexOf(path);
  if (index < 0) return;
  let targetIndex: number;
  switch (event.key) {
    case "ArrowUp": targetIndex = Math.max(0, index - 1); break;
    case "ArrowDown": targetIndex = Math.min(paths.length - 1, index + 1); break;
    case "Home": targetIndex = 0; break;
    case "End": targetIndex = paths.length - 1; break;
    default: return;
  }
  const targetPath = paths[targetIndex];
  const target = targetPath === undefined ? undefined : noteButtons.get(targetPath);
  if (!target?.isConnected) return;
  event.preventDefault();
  useKeyboardFocus();
  if (target !== button) target.focus();
}

defineExpose({ focusFirstNote, focusLocation });
</script>

<template>
  <nav id="notebook-notes" :aria-label="'Notes in ' + notebook.label"
    :aria-describedby="hasDraft ? 'note-switch-hint' : undefined">
    <h2 class="path-label"><bdi>{{ notebook.label }}</bdi></h2>
    <p v-if="hasDraft" id="note-switch-hint" class="muted">{{ noteSwitchHint }}</p>
    <p v-if="notebook.diagnosticCount" class="warning" role="status">
      <strong>Partial inspection.</strong> Entries skipped: {{ notebook.diagnosticCount }}.
    </p>
    <div class="folder-controls" role="group" aria-label="Folder navigation">
      <button v-if="folder" type="button" class="control" :aria-disabled="choosing || hasDraft"
        :disabled="hasDraft" @click="showFolder(null)">All notes</button>
      <button v-else type="button" class="control" :aria-disabled="choosing || hasDraft"
        :disabled="hasDraft" @click="showFolder('')">Browse folders</button>
      <button v-if="folder && folderPath" type="button" class="control" aria-label="Up to parent folder"
        :aria-disabled="choosing || hasDraft" :disabled="hasDraft" @click="goUp">Up</button>
      <button v-if="selectedPath !== null && !invalidated" type="button" class="control"
        :aria-disabled="choosing || hasDraft" :disabled="hasDraft" @click="revealContainingFolder">Show containing folder</button>
    </div>
    <h3 ref="locationHeading" class="sidebar-location path-label" tabindex="-1">
      <bdi v-if="folderPath">{{ folderPath }}/</bdi>
      <span v-else>{{ folder ? 'Notebook root' : 'All notes' }}</span>
    </h3>
    <ul v-if="folder?.children.length" class="note-list" role="list" aria-label="Child folders">
      <li v-for="child in folder.children" :key="child.path">
        <button type="button" :aria-label="'Open folder ' + child.path + '/'" :aria-disabled="choosing || hasDraft"
          :disabled="hasDraft" @click="showFolder(child.path)">
          <bdi class="path-label">{{ child.name }}/</bdi>
        </button>
      </li>
    </ul>
    <div ref="notesNav" :key="folderPath === null ? 'all-notes' : 'folder:' + folderPath">
      <template v-for="group in visibleGroups" :key="group.notes[0]?.path">
        <h4 v-if="!folder" class="group-label path-label"><bdi v-if="group.parent">{{ group.parent }}/</bdi><span v-else>Notebook root</span></h4>
        <ul v-if="group.notes.length" class="note-list" role="list">
          <li v-for="entry in group.notes" :key="entry.path">
            <button :ref="element => setNoteButton(entry.path, element as HTMLButtonElement | null)"
              type="button" :aria-current="selectedPath === entry.path ? 'true' : undefined"
              :aria-label="entry.path" :aria-disabled="choosing || composing || invalidated"
              aria-keyshortcuts="ArrowUp ArrowDown Home End"
              :disabled="composing || invalidated"
              @click="open(entry.path)" @keydown="moveNoteFocus($event, entry.path)">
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
</template>
