<script setup lang="ts">
import { computed, ref, shallowRef, triggerRef, watch } from "vue";
import { HEIGHT, WIDTH, Sketch, sample, strokePath, toolFor, type InkMode, type InkTool, type Point, type Stroke } from "./sketch-ink";
import { useSketchPen, type PenEvent } from "./useSketchPen";

const props = defineProps<{ strokes: readonly Stroke[]; blocked: boolean; cannotPublish?: boolean; panel: HTMLElement | null }>();
const emit = defineEmits<{ publish: [strokes: readonly Stroke[]] }>();
const sketch = shallowRef(new Sketch(props.strokes));
const surface = ref<SVGSVGElement | null>(null);
const mode = ref<InkMode>("pen");
const tool = ref<InkTool>("draw");
const status = ref("");
const mouseHint = "This press was reported as mouse input. Choose Mouse or trackpad for fixed-width drawing with input reported as a mouse.";
const nativeUnavailable = "Native pen input is unavailable. Mouse or trackpad mode draws at a fixed width with input reported as a mouse.";
const committed = computed(() => sketch.value.strokes);
const paths = computed(() => committed.value.map(strokePath));
const draftPath = computed(() => strokePath(sketch.value.active?.points ?? []));

function pointFor(clientX: number, clientY: number, inverse: DOMMatrix,
  pressure: number | null, previousWidth?: number, requireInside = false) {
  const { x, y } = new DOMPoint(clientX, clientY).matrixTransform(inverse);
  if (Number.isFinite(x) && Number.isFinite(y)
      && (!requireInside || (x >= 0 && x < WIDTH && y >= 0 && y < HEIGHT))) {
    return sample(x, y, pressure, previousWidth);
  }
}

function release(id: number) {
  if (surface.value?.hasPointerCapture(id)) surface.value.releasePointerCapture(id);
}

function finish(id: number, message = "") {
  if (!sketch.value.finish(id)) return;
  status.value = message;
  triggerRef(sketch);
}

function interrupt() {
  const active = sketch.value.active;
  if (active) {
    finish(active.id, "Visible edits kept.");
    if (active.id !== nativeId) release(active.id);
  }
}

function down(event: PointerEvent) {
  const svg = surface.value;
  if (!svg || sketch.value.active) return;
  const selected = nativePen && mode.value === "pen" ? null : toolFor(event, mode.value, tool.value);
  if (!selected) {
    // WebKit can report an unclaimed physical pen press as a DOM mouse press.
    if (!nativePen && mode.value === "pen" && event.pointerType === "mouse" && event.button === 0) {
      status.value = mouseHint;
    }
    return;
  }
  const inverse = svg.getScreenCTM()?.inverse();
  const point = inverse && pointFor(event.clientX, event.clientY, inverse, domPressure(event), undefined, true);
  if (!point) return;
  try {
    svg.setPointerCapture(event.pointerId);
  } catch {
    status.value = "Pointer capture unavailable. Try a fresh contact.";
    return;
  }
  if (begin(event.pointerId, selected, point)) event.preventDefault();
  else release(event.pointerId);
}

function move(event: PointerEvent, coalesced = true) {
  const active = sketch.value.active;
  if (active?.id !== event.pointerId) return;
  const inverse = surface.value?.getScreenCTM()?.inverse();
  if (!inverse) {
    interrupt();
    return;
  }
  const events = coalesced ? event.getCoalescedEvents?.() : undefined;
  for (const detail of events?.length ? events : [event]) {
    const point = pointFor(detail.clientX, detail.clientY, inverse, domPressure(detail), active.last[2]);
    if (point && !append(active.id, point)) return;
  }
  triggerRef(sketch);
}

function domPressure(event: PointerEvent) {
  return mode.value === "pen" && event.pressure > 0 ? event.pressure : null;
}

function begin(id: number, selected: InkTool, point: Point) {
  if (!sketch.value.begin(id, selected, point)) {
    status.value = "Ink limit reached. Erase a stroke to make room.";
    return false;
  }
  status.value = "";
  triggerRef(sketch);
  return true;
}

function append(id: number, point: Point) {
  const active = sketch.value.active;
  if (active?.id !== id) return false;
  sketch.value.move(id, point);
  if (active.tool === "draw" && active.points.length === active.limit) {
    finish(id, "Stroke limit reached. Lift and start a new stroke.");
    if (id !== nativeId) release(id);
    return false;
  }
  return true;
}

// Native and DOM samples share the SVG inverse, ink limits, and undo history.
// DOM pointer IDs are non-negative. The native route owns one contact at a time.
const nativeId = -1;
function nativeEvent(event: PenEvent, inverse: DOMMatrix) {
  if (event.phase === "up") {
    finish(nativeId);
    return;
  }
  if (event.phase === "cancel") {
    finish(nativeId, "Input canceled. Visible edits kept.");
    return;
  }
  const point = pointFor(event.x, event.y, inverse, event.pressure);
  if (!point) return;
  if (event.phase === "down" && !sketch.value.active) {
    begin(nativeId, event.eraser ? "erase" : tool.value, point);
  } else if (event.phase === "move" && sketch.value.active?.id === nativeId && append(nativeId, point)) {
    triggerRef(sketch);
  }
}

const nativePen = useSketchPen(surface, () => props.panel, () => !props.blocked && mode.value === "pen",
  nativeEvent, () => finish(nativeId, "Input canceled. Visible edits kept."),
  () => { status.value = nativeUnavailable; });

watch(() => props.blocked, blocked => { if (blocked) interrupt(); });

function changeMode(event: Event) {
  interrupt();
  mode.value = (event.target as HTMLSelectElement).value === "mouse" ? "mouse" : "pen";
  if (mode.value === "mouse" && (status.value === mouseHint || status.value === nativeUnavailable)) {
    status.value = "";
  }
}

function selectTool(next: InkTool) {
  interrupt();
  tool.value = next;
}

function toolShortcut(event: KeyboardEvent) {
  if (props.blocked || event.defaultPrevented || event.isComposing || event.keyCode === 229
    || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey
    || ["SELECT", "INPUT", "TEXTAREA"].includes((event.target as HTMLElement | null)?.tagName ?? "")) return;
  const key = event.key.toLowerCase();
  if (key !== "d" && key !== "e") return;
  event.preventDefault();
  if (!event.repeat) selectTool(key === "d" ? "draw" : "erase");
}

defineExpose({ toolShortcut, interrupt });

function history(redo: boolean) {
  if (redo) sketch.value.redo();
  else sketch.value.undo();
  triggerRef(sketch);
}

function publish(event: MouseEvent) {
  if (!props.blocked && !props.cannotPublish) {
    (event?.currentTarget as HTMLButtonElement | undefined)?.focus({ preventScroll: true });
    interrupt();
    emit("publish", sketch.value.strokes);
  }
}
</script>

<template>
  <div class="ink-pad">
  <fieldset class="sketch-tools" aria-label="Ink tools" :disabled="blocked">
    <div class="sketch-tool-group" role="group" aria-label="Ink tool">
      <button class="control" type="button" aria-keyshortcuts="D" :aria-pressed="tool === 'draw'"
        @click="selectTool('draw')">Draw <kbd aria-hidden="true">D</kbd></button>
      <button class="control" type="button" aria-keyshortcuts="E" :aria-pressed="tool === 'erase'"
        @click="selectTool('erase')">Erase <kbd aria-hidden="true">E</kbd></button>
    </div>
    <div class="sketch-tool-group" role="group" aria-label="Stroke history">
      <button class="control" type="button" aria-label="Undo stroke" :disabled="!!sketch.active || !sketch.past.length"
        @click="history(false)">Undo</button>
      <button class="control" type="button" aria-label="Redo stroke" :disabled="!!sketch.active || !sketch.future.length"
        @click="history(true)">Redo</button>
    </div>
    <label class="sketch-input">Input
      <select :value="mode" @change="changeMode">
        <option value="pen">Pen only (pressure when available)</option>
        <option value="mouse">Mouse or trackpad (fixed width)</option>
      </select>
    </label>
  </fieldset>
  <svg ref="surface" class="sketch-surface" :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
    fill="#182525" role="img" aria-label="Ink drawing surface"
    @pointerdown="!blocked && down($event)" @pointermove="move($event)"
    @pointerup="move($event, false); finish($event.pointerId); release($event.pointerId)"
    @pointercancel="finish($event.pointerId, 'Input canceled. Visible edits kept.')"
    @lostpointercapture="finish($event.pointerId, 'Pointer capture lost. Visible edits kept.')"
    @dragstart.prevent @contextmenu.prevent>
    <rect class="sketch-paper" :width="WIDTH" :height="HEIGHT" />
    <path v-for="(path, index) in paths" :key="index" :d="path" />
    <path :d="draftPath" />
  </svg>
  <div class="sketch-actions">
    <button class="primary" type="button" :aria-disabled="blocked || cannotPublish" @click="publish">Add to note</button>
    <slot />
  </div>
  <p class="sketch-help">Adding ink places an SVG reference in the note draft. The draft has not been
    written to the note on disk yet.</p>
  <div class="sketch-status sketch-input-status" role="status"><p v-if="status">{{ status }}</p></div>
  </div>
</template>
