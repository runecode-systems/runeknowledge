<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import NoteReader from "./NoteReader.vue";
import SketchPad from "./SketchPad.vue";
import { useEditorSketch } from "./useEditorSketch";
import { useSketchPenOwner } from "./useSketchPen";
import type { SketchNotice } from "./sketch-reference";
import {
  appendTransaction, applyCommand, markdownCommands, replay, transaction,
  type EditorBinding, type EditorSelection, type EditorState, type MarkdownCommand, type TextTransaction,
} from "./markdown-edit";

const props = defineProps<{
  id: string;
  binding: EditorBinding;
  draft: { result?: string };
  source: string | null;
  external: { content: string } | null;
  saving: boolean;
  recovering: boolean;
  dirty: boolean;
  reportSketch: (notice: SketchNotice, notebookLabel: string) => void;
  notebookLabel: string;
}>();
const binding = props.binding;
const field = ref<HTMLTextAreaElement | null>(null);
const palette = ref<HTMLElement | null>(null);
const paletteToggle = ref<HTMLButtonElement | null>(null);
const open = ref(false);
const enteringPalette = ref(false);
const blocked = computed(() => props.saving || props.recovering || binding.composing);
const commandsBlocked = computed(() => blocked.value || !binding.writable() || props.draft.result === "invalidated");
const mac = typeof navigator !== "undefined" && /Mac/.test(navigator.platform);
const fieldFocused = ref(false);
const menuHistory = computed(() => {
  if (!menuFocused() || !binding.current()) return null;
  const writable = binding.writable() && !binding.composing;
  return {
    undo: writable ? binding.history.undo.at(-1) : undefined,
    redo: writable ? binding.history.redo.at(-1) : undefined,
  };
});
defineExpose({ field, menuHistory, moveMenuHistory, interruptSketch });

const notebookLabel = props.notebookLabel;
const sketch = useEditorSketch(binding, field,
  () => binding === props.binding,
  snapshot, (before, after) => {
    breakInputRun();
    record(before, after);
    restore(after, true);
  }, notice => props.reportSketch(notice, notebookLabel));
const { panel: sketchPanel, toggle: sketchToggle } = sketch;
const sketchPad = ref<InstanceType<typeof SketchPad> | null>(null);
const activateSketchPen = useSketchPenOwner(sketchPanel);

function interruptSketch() {
  // End the gesture while keeping the native route available for a fresh contact.
  sketchPad.value?.interrupt();
}

function leaveSketchPanel(event: FocusEvent) {
  if (sketchPanel.value?.contains(event.relatedTarget as Node | null)) return;
  interruptSketch();
  sketch.losePublicationFocus();
}

function keepSketchFocus(event: MouseEvent) {
  const target = event.target as HTMLElement;
  if (event.button === 0 && target.closest("button") &&
      sketchPanel.value?.contains(target.ownerDocument.activeElement)) event.preventDefault();
}

function sketchKey(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  if (event.key === "Escape") {
    event.preventDefault();
    sketch.cancel();
  } else {
    sketchPad.value?.toolShortcut(event);
  }
}


let paletteEntry: EditorState | undefined;
let beforeInput: EditorSelection | undefined;
let nativeHistory: { type: string; selection: EditorSelection; addressed: boolean } | undefined;
let group: { type: string; edit: TextTransaction; started: number } | undefined;
let composition: {
  before: EditorState; undo: TextTransaction[]; redo: TextTransaction[]; committed?: string;
} | undefined;

function usable() {
  return !!field.value && binding.current();
}

function addressed(event: Event) {
  return usable() && event.target === field.value && field.value!.ownerDocument.activeElement === field.value;
}

function menuFocused() {
  const input = field.value;
  return fieldFocused.value && !!input && input.ownerDocument.activeElement === input;
}

function focusField() {
  paletteEntry = undefined;
  fieldFocused.value = true;
}

function blurField() {
  fieldFocused.value = false;
  breakInputRun();
}

function selection(): EditorSelection {
  const input = field.value!;
  return {
    start: input.selectionStart ?? 0, end: input.selectionEnd ?? 0,
    direction: input.selectionDirection ?? "none", scroll: input.scrollTop ?? 0,
  };
}

function snapshot(): EditorState {
  return { text: binding.text, selection: selection() };
}

function record(before: EditorState, after: EditorState, stacks = binding.history) {
  const edit = transaction(before, after);
  binding.history.undo = edit ? appendTransaction(stacks.undo, edit) : stacks.undo;
  binding.history.redo = edit ? [] : stacks.redo;
  binding.update(after);
}

function recordInput(before: EditorState, after: EditorState, type: string, captured: boolean) {
  const { start, end } = before.selection;
  const caret = after.selection.start;
  const typing = type === "insertText" && caret > start;
  const backward = type === "deleteContentBackward" && caret < start;
  const forward = type === "deleteContentForward" && caret === start;
  const offset = backward ? caret : start;
  const removed = typing ? "" : before.text.slice(offset, backward ? start : start + before.text.length - after.text.length);
  const inserted = typing ? after.text.slice(start, caret) : "";
  const size = removed.length + inserted.length;
  if (!captured || start !== end || caret !== after.selection.end || !(typing || backward || forward)
    || !size || size > 128 || /[\r\n]/.test(removed + inserted)
    || before.text.slice(0, offset) + inserted + before.text.slice(offset + removed.length) !== after.text) {
    group = undefined;
    record(before, after);
    return;
  }

  const now = performance.now();
  let edit = { start: offset, removed, inserted, before: before.selection, after: after.selection };
  let undo = binding.history.undo;
  let started = now;
  // Anchor deltas at the caret so repeated characters still group at the edit location.
  if (group?.type === type && group.edit === undo.at(-1) && now - group.started <= 750
    && group.edit.after.start === start && group.edit.removed.length + group.edit.inserted.length + size <= 128) {
    const previous = group.edit;
    edit = {
      start: backward ? offset : previous.start,
      removed: backward ? removed + previous.removed : previous.removed + removed,
      inserted: previous.inserted + inserted, before: previous.before, after: after.selection,
    };
    undo = undo.slice(0, -1);
    started = group.started;
  }
  group = { type, edit, started };
  binding.history.undo = appendTransaction(undo, edit);
  binding.history.redo = [];
  binding.update(after);
}

function breakInputRun() {
  group = undefined;
  beforeInput = undefined;
  nativeHistory = undefined;
  if (!binding.composing) composition = undefined;
}

function saveDraft() {
  breakInputRun();
  if (usable()) return binding.save();
}

function restore(state: EditorState, focus: boolean) {
  const input = field.value!;
  // Keep the selection current before a pane switch can capture it.
  if (input.value !== state.text) input.value = state.text;
  if (focus) input.focus({ preventScroll: true });
  const { start, end, direction, scroll } = state.selection;
  input.setSelectionRange(start, end, direction);
  input.scrollTop = scroll;
}

function format(command: MarkdownCommand) {
  if (!usable() || !binding.writable() || commandsBlocked.value) return;
  breakInputRun();
  const before = paletteState() ?? snapshot();
  paletteEntry = undefined;
  const after = applyCommand(command, before);
  record(before, after);
  restore(after, true);
}

function moveHistory(redo: boolean, focus = false) {
  if (!usable() || !binding.writable() || binding.composing) return;
  breakInputRun();
  const from = redo ? "redo" : "undo";
  const to = redo ? "undo" : "redo";
  const edit = binding.history[from].at(-1);
  if (!edit) return;
  const after = replay(binding.text, edit, redo);
  binding.history[from] = binding.history[from].slice(0, -1);
  binding.history[to] = [...binding.history[to], edit];
  binding.update(after);
  restore(after, focus);
}

function moveMenuHistory(redo: boolean) {
  if (menuFocused()) moveHistory(redo);
}

function isHistory(event: InputEvent) {
  return event.inputType === "historyUndo" || event.inputType === "historyRedo";
}

function isComposition(event: InputEvent) {
  return event.isComposing || event.inputType === "insertCompositionText"
    || event.inputType === "insertFromComposition" || event.inputType === "deleteCompositionText";
}

function isLateCommit(event: InputEvent, text: string) {
  if (event.inputType !== "insertText" || !composition?.committed) return false;
  const { before, committed } = composition;
  const { start, end } = before.selection;
  return (event.data == null || event.data === committed)
    && text === before.text.slice(0, start) + committed + before.text.slice(end);
}

function prepareInput(event: InputEvent) {
  nativeHistory = undefined;
  if (isHistory(event)) {
    // WebKit can target the original edit's textarea even after focus moved.
    const accepted = !event.defaultPrevented && event.isTrusted && addressed(event) && !binding.composing;
    if (event.cancelable) {
      event.preventDefault();
      if (accepted) moveHistory(event.inputType === "historyRedo");
    } else if (usable()) {
      nativeHistory = { type: event.inputType, selection: selection(), addressed: accepted };
    }
    return;
  }
  if (usable()) beforeInput = selection();
}

function change(event: InputEvent) {
  if (!usable()) return;
  if (isHistory(event)) {
    const pending = nativeHistory?.type === event.inputType ? nativeHistory : undefined;
    nativeHistory = undefined;
    if (pending?.addressed && event.isTrusted && addressed(event) && binding.writable() && !binding.composing) {
      // Replace the native mutation before applying the draft transaction.
      restore({ text: binding.text, selection: pending.selection }, false);
      moveHistory(event.inputType === "historyRedo");
    } else {
      restore({ text: binding.text, selection: pending?.selection ?? selection() }, false);
    }
    return;
  }
  nativeHistory = undefined;
  if (!binding.writable()) return;
  const after = { text: (event.target as HTMLTextAreaElement).value, selection: selection() };
  const captured = beforeInput !== undefined;
  const before = { text: binding.text, selection: beforeInput ?? after.selection };
  beforeInput = undefined;
  if (binding.composing) {
    binding.update(after);
  } else if (composition && (isComposition(event) || isLateCommit(event, after.text))) {
    // The commit can arrive as plain insertText after compositionend.
    record(composition.before, after, composition);
    if (!isComposition(event)) composition = undefined;
  } else {
    composition = undefined;
    recordInput(before, after, event.inputType, captured);
  }
}

function startComposition() {
  if (!usable() || !binding.writable() || binding.composing) return;
  breakInputRun();
  composition = { before: snapshot(), ...binding.history };
  binding.compose(true);
}

function endComposition(event: CompositionEvent) {
  if (!usable() || !binding.composing || !composition) return;
  const after = { text: (event.target as HTMLTextAreaElement).value, selection: selection() };
  record(composition.before, after, composition);
  composition.committed = event.data;
  beforeInput = undefined;
  // Some engines deliver the final input after compositionend. Use the
  // committed payload for a simple replacement and let input settle the
  // editor itself. For other replacements, wait for the final input.
  const { before } = composition;
  const prefix = before.text.slice(0, before.selection.start);
  const suffix = before.text.slice(before.selection.end);
  const simple = after.text.length >= prefix.length + suffix.length
    && after.text.startsWith(prefix) && after.text.endsWith(suffix);
  let committed = null;
  if (event.data === undefined) committed = after.text;
  else if (event.data === "") committed = before.text;
  else if (simple) committed = prefix + event.data + suffix;
  else if (after.text.slice(0, after.selection.start).endsWith(event.data)) committed = after.text;
  binding.compose(false, committed);
}

function keepFieldFocus(event: MouseEvent) {
  // Cancel the button's focus transfer while leaving click activation intact.
  if (event.button === 0 && menuFocused()) event.preventDefault();
}

async function togglePalette(focusCommands: boolean) {
  if (!usable() || !binding.writable() || commandsBlocked.value) return;
  if (open.value) {
    closePalette();
    return;
  }
  breakInputRun();
  open.value = true;
  enteringPalette.value = focusCommands;
  if (!focusCommands) return;

  const input = field.value!;
  const active = input.ownerDocument.activeElement;
  paletteEntry = snapshot();
  await nextTick();
  if (usable() && !commandsBlocked.value && open.value && enteringPalette.value
    && input === field.value && input.ownerDocument.activeElement === active) {
    palette.value?.querySelector("button")?.focus({ preventScroll: true });
  }
}

function paletteState() {
  return open.value && paletteEntry?.text === binding.text && !menuFocused() ? paletteEntry : undefined;
}

function closePalette() {
  const state = paletteState();
  open.value = false;
  paletteEntry = undefined;
  if (!usable()) return;
  if (state) restore(state, true);
  else field.value?.focus({ preventScroll: true });
}

function shortcut(event: KeyboardEvent) {
  const key = event.key.toLowerCase();
  const modifier = mac ? event.metaKey && !event.ctrlKey : event.ctrlKey && !event.metaKey;
  const ime = event.isComposing || event.keyCode === 229 || binding.composing;
  if (!ime) {
    composition = undefined;
    if (modifier || key === "tab" || key.startsWith("arrow") || ["home", "end", "pageup", "pagedown"].includes(key)) {
      breakInputRun();
    }
  }
  if (event.defaultPrevented) return;
  if (open.value && !ime && key === "tab" && !event.ctrlKey && !event.metaKey && !event.altKey) enteringPalette.value = false;
  if (!ime && key === "escape" && open.value && usable()) {
    event.preventDefault();
    closePalette();
    return;
  }
  if (!modifier || event.altKey) return;
  const inField = addressed(event);
  if (!ime && key === "p" && event.shiftKey) {
    const target = event.target as Node | null;
    const inCommands = usable() && target === field.value!.ownerDocument.activeElement
      && (target === paletteToggle.value || palette.value?.contains(target));
    if (!inField && !inCommands) return;
    event.preventDefault();
    if (!event.repeat) void togglePalette(true);
    return;
  }
  if (!inField) return;
  if (key === "z" || (ime && event.keyCode === 229 && event.code === "KeyZ")) {
    event.preventDefault();
    if (!ime && !event.repeat) moveHistory(event.shiftKey);
    return;
  }
  if (ime) return;
  const command = markdownCommands.find(item => ("shift" in item)
    ? event.shiftKey && item.key === event.code
    : !event.shiftKey && item.shortcut.toLowerCase() === key);
  if (!command) return;
  event.preventDefault();
  if (!event.repeat) format(command.id);
}

function keyShortcut(key: string) {
  return `${mac ? "Meta" : "Control"}+${key}`;
}

function commandShortcut(command: (typeof markdownCommands)[number], aria: boolean) {
  const key = ("shift" in command ? "Shift+" : "") + command.shortcut;
  return aria ? keyShortcut(key) : `${mac ? "⌘" : "Ctrl+"}${key}`;
}
</script>


<template>
  <div class="source-editor" @keydown="shortcut">
    <div class="modes">
      <button class="primary" :class="{ 'is-pending': saving }" type="button"
        :disabled="saving || recovering || binding.composing || !!draft.result"
        @click="saveDraft" :aria-keyshortcuts="keyShortcut('S')">Save</button>
      <button v-if="draft.result && draft.result !== 'invalidated' && draft.result !== 'comparison'" class="control"
        :class="{ 'is-pending': recovering }" type="button"
        :disabled="recovering || binding.composing" @click="usable() && binding.recover()">Reread original note</button>
      <button class="control" type="button" :disabled="saving || recovering || binding.composing" @click="usable() && binding.discard()">
        {{ draft.result || dirty || binding.composing ? 'Discard changes' : 'Cancel' }}
      </button>
      <button v-if="binding.discardUnconfirmed" class="control" type="button"
        :disabled="blocked" @click="binding.closeEditor()">Close editor without clearing recovery</button>
      <button ref="paletteToggle" class="control" type="button" :disabled="commandsBlocked" :aria-expanded="open"
        :aria-controls="id + '-commands'" :aria-keyshortcuts="keyShortcut('Shift+P')"
        @mousedown="keepFieldFocus" @click="togglePalette($event.detail === 0)">Commands</button>
      <button ref="sketchToggle" class="control" type="button"
        :disabled="commandsBlocked || !binding.sketchTarget" :aria-disabled="!!sketch.edit.value"
        :aria-expanded="!!sketch.edit.value" :aria-controls="sketch.edit.value ? id + '-sketch' : undefined"
        @mousedown="keepFieldFocus" @click="sketch.open">Insert Sketch</button>
      <button class="control" type="button" :disabled="blocked || !binding.history.undo.length"
        :aria-keyshortcuts="keyShortcut('Z')" @click="moveHistory(false, true)">Undo</button>
      <button class="control" type="button" :disabled="blocked || !binding.history.redo.length"
        :aria-keyshortcuts="keyShortcut('Shift+Z')" @click="moveHistory(true, true)">Redo</button>
    </div>
    <div v-if="open" :id="id + '-commands'" ref="palette" class="markdown-commands"
      :class="{ 'palette-entry': enteringPalette }"
      role="group" aria-label="Markdown commands">
      <button v-for="command in markdownCommands" :key="command.id" class="control"
        type="button" :disabled="commandsBlocked" :aria-keyshortcuts="commandShortcut(command, true)"
        @mousedown="keepFieldFocus" @click="format(command.id)">
        {{ command.label }} <kbd aria-hidden="true">{{ commandShortcut(command, false) }}</kbd>
      </button>
    </div>
    <section v-if="sketch.edit.value" :id="id + '-sketch'" ref="sketchPanel" class="sketch-panel"
      tabindex="-1" aria-label="Sketch editor" @focusin="activateSketchPen"
      @focusout="leaveSketchPanel" @keydown="sketchKey" @mousedown="keepSketchFocus">
      <SketchPad v-if="sketch.strokes.value" ref="sketchPad" :strokes="sketch.strokes.value"
        :panel="sketchPanel" :blocked="commandsBlocked || sketch.stale.value || sketch.publishing.value"
        @publish="sketch.publish">
        <button class="control" type="button" @click="sketch.cancel">
          {{ sketch.publishing.value ? "Close sketch" : "Cancel sketch" }}
        </button>
      </SketchPad>
      <button v-else class="control" type="button" @click="sketch.cancel">Cancel sketch</button>
      <div class="sketch-status" role="status" aria-label="Sketch note status">
        <p v-if="sketch.status.value">{{ sketch.status.value }}</p>
        <p v-else-if="sketch.stale.value">The original source anchor changed or the sketch editor lost focus. Cancel the sketch and open it again at the intended insertion point.</p>
      </div>
    </section>
    <div class="edit-split">
      <div class="edit-source">
        <label :for="id">Markdown source</label>
        <textarea :id="id" ref="field" :value="binding.text"
          :readonly="saving || recovering || draft.result === 'comparison'" spellcheck="false" autocapitalize="off" autocomplete="off"
          @beforeinput="prepareInput" @input="change" @compositionstart="startComposition"
          @compositionend="endComposition" @focus="focusField" @blur="blurField"
          @pointerdown="breakInputRun" @select="sketch.checkAnchor" @selectionchange="sketch.checkAnchor" />
      </div>
      <section class="side-preview" aria-label="Live preview">
        <h3>Live preview</h3>
        <NoteReader :content="source ?? binding.text" mode="read" />
      </section>
    </div>
    <div v-if="external">
      <h3>Current on-disk source</h3>
      <NoteReader :content="external.content" mode="source" />
    </div>
  </div>
</template>
