<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, watch } from "vue";
import NoteReader from "./NoteReader.vue";
import RecoveryComparison from "./RecoveryComparison.vue";
import FloatingPanel from "./FloatingPanel.vue";
import InkText from "./InkText.vue";
import InkInsertPicker from "./InkInsertPicker.vue";
import InkPlacementSurface from "./InkPlacementSurface.vue";
import { textareaInkAnchor } from "./ink-window";
import type { InkPosition } from "./ink-placement";
import SketchPad from "./SketchPad.vue";
import { useEditorSketch, type InkPlacement } from "./useEditorSketch";
import { useSketchPenOwner } from "./useSketchPen";
import { inkReferences, validInkTitle, type InkReference, type SketchNotice } from "./sketch-reference";
import {
  appendTransaction, applyCommand, markdownCommands, replay, transaction,
  type EditorBinding, type EditorSelection, type EditorState, type MarkdownCommand, type TextTransaction,
} from "./markdown-edit";

const props = defineProps<{
  id: string;
  binding: EditorBinding;
  draft: { result?: string; original: string };
  source: string | null;
  external: { content: string | null } | null;
  saving: boolean;
  recovering: boolean;
  dirty: boolean;
  reportSketch: (notice: SketchNotice, notebookLabel: string) => void;
  notebookLabel: string;
  inkHost?: HTMLElement | null;
  activatePane?: () => void;
}>();
defineEmits<{ refresh: [] }>();
const binding = props.binding;
const field = ref<HTMLTextAreaElement | null>(null);
const palette = ref<HTMLElement | null>(null);
const rawMarkdown = ref(false);
const showInk = ref(false);
const inkSource = ref<HTMLElement | null>(null);
const insertButton = ref<HTMLButtonElement | null>(null);
const insert = shallowRef<{
  phase: "pick" | "place";
  trigger: HTMLElement | null;
  x: number;
  y: number;
  source: string;
  target: InkPlacement["target"];
  undo: InkPlacement["undo"];
  redo: InkPlacement["redo"];
  caret: number;
}>();
let pointer: { x: number; y: number } | undefined;
function trackPointer(event: PointerEvent) {
  if (event.pointerType === "mouse" || event.pointerType === "pen") pointer = { x: event.clientX, y: event.clientY };
}
const hasInk = computed(() => inkReferences(binding.text).length > 0);
const sourceIsRaw = computed(() => rawMarkdown.value || !hasInk.value);
const paletteToggle = ref<HTMLButtonElement | null>(null);
const open = ref(false);
const enteringPalette = ref(false);
const blocked = computed(() => props.saving || props.recovering || binding.composing);
const confirmAbandon = ref(false);
const abandonButton = ref<HTMLButtonElement | null>(null);
const keepDraftButton = ref<HTMLButtonElement | null>(null);
async function askToAbandon(show: boolean) {
  if (!binding.current()) return;
  confirmAbandon.value = show;
  await nextTick();
  if (binding.current() && confirmAbandon.value === show) {
    (show ? keepDraftButton.value : abandonButton.value)?.focus();
  }
}
function abandonDraft() {
  if (!confirmAbandon.value || binding.abandonBlocked || !binding.current()) return;
  confirmAbandon.value = false;
  binding.abandon();
}
const editingBlocked = computed(() => blocked.value || !binding.writable() || props.draft.result === "invalidated");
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
defineExpose({ field, focusDraft, menuHistory, moveMenuHistory, addInkAt, saveDraft, interruptSketch, containsInkFocus });

const notebookLabel = props.notebookLabel;
const sketch = useEditorSketch(binding, field,
  () => binding === props.binding,
  snapshot, (before, after) => {
    breakInputRun();
    record(before, after);
    restore(after, sourceIsRaw.value);
    if (!sourceIsRaw.value) {
      void nextTick().then(() => {
        if (usable() && binding.text === after.text && !sketch.edit.value) {
          inkSource.value?.querySelector<HTMLButtonElement>(`[data-ink-end="${after.selection.start}"]`)?.focus({ preventScroll: true });
        }
      });
    }
  }, notice => props.reportSketch(notice, notebookLabel));
const commandsUnavailable = computed(() => !sourceIsRaw.value || !!insert.value || !!sketch.edit.value);
const commandsBlocked = computed(() => editingBlocked.value || commandsUnavailable.value);
const comparisonOnly = computed(() => props.source !== null &&
  ["comparison", "external", "publication"].includes(props.draft.result ?? ""));
const recoveryRefresh = ref<HTMLButtonElement | null>(null);
function focusDraft() {
  (comparisonOnly.value ? recoveryRefresh.value : field.value)?.focus({ preventScroll: true });
}
watch(comparisonOnly, async (show) => {
  const target = show ? field.value : recoveryRefresh.value;
  if (!target || target.ownerDocument.activeElement !== target) return;
  await nextTick();
  if (!binding.current() || comparisonOnly.value !== show) return;
  const owner = target.ownerDocument;
  if (!owner.activeElement || !owner.activeElement.isConnected || owner.activeElement === owner.body) focusDraft();
});
const saveBlocked = computed(() => editingBlocked.value || !!props.draft.result || !!sketch.edit.value || !!insert.value);
watch(commandsUnavailable, unavailable => {
  if (unavailable) {
    open.value = false;
    paletteEntry = undefined;
  }
}, { flush: "sync" });
const { panel: sketchPanel, toggle: sketchToggle } = sketch;
const sketchPad = ref<InstanceType<typeof SketchPad> | null>(null);
const activateSketchPen = useSketchPenOwner(sketchPanel);
function activateInk() {
  props.activatePane?.();
  activateSketchPen?.();
}

async function toggleRawMarkdown() {
  rawMarkdown.value = !rawMarkdown.value;
  await nextTick();
  if (sourceIsRaw.value && !sketch.edit.value) field.value?.focus({ preventScroll: true });
}

async function addInk() {
  if (insert.value) return;
  if (!sourceIsRaw.value) {
    rawMarkdown.value = true;
    await nextTick();
    field.value?.focus({ preventScroll: true });
  }
  await sketch.open();
}

function addInkAt(placement: InkPlacement, trigger?: HTMLElement) {
  return sketch.open(undefined, trigger, placement);
}

function beginInsert(event?: MouseEvent) {
  const input = field.value;
  const target = binding.sketchTarget;
  if (!input || !target || editingBlocked.value || sketch.edit.value || insert.value) return;
  const document = input.ownerDocument;
  const trigger = window.document.activeElement === input ? input
    : (event?.currentTarget ?? window.document.activeElement) as HTMLElement | null;
  const rect = (sourceIsRaw.value ? textareaInkAnchor(input) : undefined) ?? insertButton.value?.getBoundingClientRect?.();
  const point = event?.detail ? { x: event.clientX, y: event.clientY } : pointer ?? { x: rect?.left ?? 80, y: rect?.bottom ?? 80 };
  open.value = false;
  paletteEntry = undefined;
  insert.value = { phase: "pick", trigger, ...point, target, source: binding.text, caret: selection().end,
    undo: binding.history.undo, redo: binding.history.redo };
}
function closeInsert(restore = true) {
  const trigger = insert.value?.trigger;
  insert.value = undefined;
  if (restore && trigger?.isConnected && binding.current()) void nextTick().then(() => trigger.focus({ preventScroll: true }));
}
function chooseInk() {
  if (insert.value?.phase === "pick") insert.value = { ...insert.value, phase: "place" };
}
async function placeInk(position: InkPosition) {
  const intent = insert.value;
  if (intent?.phase !== "place") return;
  closeInsert(false);
  await nextTick();
  // A placement belongs only to this precise pane, note snapshot and draft generation.
  if (usable() && binding.sketchTarget === intent.target && binding.text === intent.source &&
    binding.history.undo === intent.undo && binding.history.redo === intent.redo) {
    await addInkAt({ ...position, target: intent.target, source: intent.source, undo: intent.undo, redo: intent.redo },
      intent.trigger?.isConnected ? intent.trigger : undefined);
  }
}
watch(() => [binding.sketchTarget, binding.text, binding.history.undo, binding.history.redo, editingBlocked.value],
  () => { if (insert.value) closeInsert(false); }, { flush: "sync" });

function editInk(reference: InkReference, event: MouseEvent) {
  if (editingBlocked.value || insert.value) return;
  void sketch.open(reference, event.currentTarget as HTMLElement);
}

function interruptSketch() {
  // End the gesture while keeping the native route available for a fresh contact.
  sketchPad.value?.interrupt();
}

function containsInkFocus(target: Node | null) {
  return sketchPanel.value?.contains(target) ?? false;
}

function leaveSketchPanel(event: FocusEvent) {
  if (containsInkFocus(event.relatedTarget as Node | null)) return;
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
    if (event.repeat || sketchPad.value?.dismissPalette()) {
      event.stopPropagation();
      return;
    }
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
  if (saveBlocked.value) return;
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
  if (!ime && inField && event.code === "KeyL" && event.shiftKey) {
    event.preventDefault();
    if (!event.repeat) beginInsert();
    return;
  }
  if (!ime && !commandsBlocked.value && key === "p" && event.shiftKey) {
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
  if (commandsBlocked.value) return;
  const command = markdownCommands.find(item => ("shift" in item)
    ? event.shiftKey && item.key === event.code
    : !event.shiftKey && item.shortcut.toLowerCase() === key);
  if (!command) return;
  event.preventDefault();
  if (!event.repeat) format(command.id);
}

const inkNotice = computed(() => sketch.status.value ||
  (sketch.stale.value ? "The original source anchor changed or the ink window lost focus. Close the ink and open it again at the intended insertion point." :
    !validInkTitle(sketch.title.value) ? "Use a title without brackets or backslashes." : ""));

function keyShortcut(key: string) {
  return `${mac ? "Meta" : "Control"}+${key}`;
}

function commandShortcut(command: (typeof markdownCommands)[number], aria: boolean) {
  const key = ("shift" in command ? "Shift+" : "") + command.shortcut;
  return aria ? keyShortcut(key) : `${mac ? "⌘" : "Ctrl+"}${key}`;
}
</script>


<template>
  <div class="source-editor" @keydown="shortcut" @pointermove="trackPointer">
    <div class="modes">
      <button class="primary" :class="{ 'is-pending': saving }" type="button"
        :disabled="saveBlocked"
        @click="saveDraft" :aria-keyshortcuts="keyShortcut('S')">Save</button>
      <button v-if="!draft.result" class="control" type="button" :disabled="blocked"
        @click="$emit('refresh')">Check for outside changes</button>
      <button v-if="draft.result && draft.result !== 'invalidated'" ref="recoveryRefresh" class="control"
        :class="{ 'is-pending': recovering }" type="button"
        :disabled="recovering || binding.composing" @click="binding.current() && binding.recover()">{{ draft.result === 'external' || draft.result === 'comparison'
          ? 'Refresh comparison' : 'Reread original note' }}</button>
      <button v-if="!binding.publicationPaused" class="control" type="button"
        :disabled="saving || recovering || binding.composing" @click="binding.current() && binding.discard()">
        {{ draft.result || dirty || binding.composing ? 'Discard changes' : 'Cancel' }}
      </button>
      <button v-if="binding.publicationPaused || binding.discardUnconfirmed" ref="abandonButton" class="control"
        type="button" :disabled="binding.abandonBlocked" :aria-expanded="confirmAbandon"
        @click="askToAbandon(!confirmAbandon)">Abandon local draft</button>
      <button ref="paletteToggle" class="control" type="button" :disabled="commandsBlocked" :aria-expanded="open"
        :aria-controls="id + '-commands'" :aria-keyshortcuts="keyShortcut('Shift+P')"
        @mousedown="keepFieldFocus" @click="togglePalette($event.detail === 0)">Commands</button>
      <button ref="insertButton" class="control" type="button" aria-haspopup="dialog"
        :disabled="editingBlocked || !binding.sketchTarget || !!sketch.edit.value"
        :aria-expanded="!!insert" :aria-keyshortcuts="keyShortcut('Shift+L')"
        @mousedown="keepFieldFocus" @click="beginInsert">Insert</button>
      <button ref="sketchToggle" class="control" type="button"
        :disabled="editingBlocked || !binding.sketchTarget || !!insert" :aria-disabled="!!sketch.edit.value"
        :aria-expanded="!!sketch.edit.value" :aria-controls="sketch.edit.value ? id + '-sketch' : undefined"
        @mousedown="keepFieldFocus" @click="addInk">Add Ink</button>
      <button class="control" type="button" :disabled="editingBlocked || !binding.history.undo.length"
        :aria-keyshortcuts="keyShortcut('Z')" @click="moveHistory(false, true)">Undo</button>
      <button class="control" type="button" :disabled="editingBlocked || !binding.history.redo.length"
        :aria-keyshortcuts="keyShortcut('Shift+Z')" @click="moveHistory(true, true)">Redo</button>
    </div>
    <div v-if="confirmAbandon && (binding.publicationPaused || binding.discardUnconfirmed)"
      role="group" :aria-labelledby="id + '-abandon-warning'">
      <p :id="id + '-abandon-warning'">Abandon this open draft? Copy any text you want to keep first.
        This leaves the original Markdown, any saved recovery copies, and publication history on disk.</p>
      <button ref="keepDraftButton" class="control" type="button" @click="askToAbandon(false)">Keep local draft</button>
      <button class="control" type="button" :disabled="binding.abandonBlocked"
        @click="abandonDraft">Confirm abandon local draft</button>
    </div>
    <p v-if="!sketch.edit.value && sketch.status.value" role="status">{{ sketch.status.value }}</p>
    <div v-if="open" :id="id + '-commands'" ref="palette" class="markdown-commands"
      :class="{ 'palette-entry': enteringPalette }"
      role="group" aria-label="Markdown commands">
      <button v-for="command in markdownCommands" :key="command.id" class="control"
        type="button" :disabled="commandsBlocked" :aria-keyshortcuts="commandShortcut(command, true)"
        @mousedown="keepFieldFocus" @click="format(command.id)">
        {{ command.label }} <kbd aria-hidden="true">{{ commandShortcut(command, false) }}</kbd>
      </button>
    </div>
    <FloatingPanel v-if="sketch.edit.value" :id="id + '-sketch'" :host="inkHost" :set-element="sketch.setPanel"
      :anchor="sketch.edit.value.anchor" :title="sketch.edit.value.reference?.title ?? 'Ink editor'"
      @focusin.stop="activateInk" @focusout="leaveSketchPanel" @keydown="sketchKey" @mousedown="keepSketchFocus"
      @close="sketch.cancel" @geometry-start="sketchPad?.interrupt()">
      <label v-if="sketch.strokes.value" class="ink-title">Title
        <input :value="sketch.title.value" @input="sketch.title.value = ($event.target as HTMLInputElement).value" maxlength="120" :disabled="sketch.publishing.value || sketch.stale.value"
          :aria-invalid="!validInkTitle(sketch.title.value)" />
      </label>
      <SketchPad v-if="sketch.strokes.value" ref="sketchPad" :strokes="sketch.strokes.value"
        :panel="sketchPanel" :blocked="editingBlocked || sketch.stale.value || sketch.publishing.value"
        :cannot-publish="!validInkTitle(sketch.title.value)"
        :note-status="inkNotice" @publish="sketch.publish" />
      <div v-else class="sketch-status" role="status" aria-label="Ink note status" :title="inkNotice" tabindex="0">
        <p>{{ inkNotice }}</p>
      </div>
    </FloatingPanel>
    <InkInsertPicker v-if="insert?.phase === 'pick'" :host="inkHost" :x="insert.x" :y="insert.y"
      @choose="chooseInk" @cancel="closeInsert()" />
    <div v-if="!comparisonOnly" class="edit-split">
      <div class="edit-source">
        <div v-if="hasInk" class="modes">
          <button class="control" type="button" :aria-pressed="sourceIsRaw" :disabled="!!sketch.edit.value || !!insert"
            @click="toggleRawMarkdown">Raw Markdown</button>
          <label class="ink-toggle"><input type="checkbox" :checked="showInk" @change="showInk = ($event.target as HTMLInputElement).checked" /> Show all ink</label>
        </div>
        <InkPlacementSurface v-if="insert?.phase === 'place'" :source="insert.source" :caret="insert.caret"
          @place="placeInk" @cancel="closeInsert()" />
        <div v-if="!sourceIsRaw && insert?.phase !== 'place'" ref="inkSource" class="ink-author-source literal" aria-label="Markdown with ink" dir="auto">
          <InkText :text="binding.text" :target="binding.sketchTarget" :local-ink="sketch.local.value"
            :show-ink="showInk" @ink="editInk" />
        </div>
        <label v-show="sourceIsRaw && insert?.phase !== 'place'" :for="id">Markdown source</label>
        <textarea v-show="sourceIsRaw && insert?.phase !== 'place'" :id="id" ref="field" :value="binding.text"
          :readonly="saving || recovering || draft.result === 'comparison'" spellcheck="false" autocapitalize="off" autocomplete="off"
          @beforeinput="prepareInput" @input="change" @compositionstart="startComposition"
          @compositionend="endComposition" @focus="focusField" @blur="blurField"
          @pointerdown="breakInputRun" @select="sketch.checkAnchor" @selectionchange="sketch.checkAnchor" />
      </div>
      <section class="side-preview" aria-label="Live preview">
        <h3>Live preview</h3>
        <NoteReader :content="source ?? binding.text" mode="read" :ink-id="id + '-preview-ink'"
          :ink-host="inkHost" :ink-target="binding.sketchTarget" :local-ink="sketch.local.value" :show-ink="showInk" />
      </section>
    </div>
    <RecoveryComparison v-if="source !== null && (comparisonOnly || external)" :id="id + '-comparison'" :current="external?.content ?? null"
      :retained="source" label="Your unsaved draft" :original="draft.original" />
  </div>
</template>
