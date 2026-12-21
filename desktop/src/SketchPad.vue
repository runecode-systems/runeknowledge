<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, triggerRef, useId, watch } from "vue";
import { DEFAULT_PEN_WIDTH, HEIGHT, WIDTH, MIN_PAINT_WIDTH, MAX_PAINT_WIDTH, Sketch, sample, fillOf, opacityOf, paintOrder,
  pathOf, toolFor, type InkMode, type InkTool, type Paint, type Point, type Stroke } from "./sketch-ink";
import { currentPaint, preferences, rememberColor, selectPaint, tools, updateStyle, type PaintTool } from "./ink-preferences";
import InkPalette from "./InkPalette.vue";
import { useSketchPen, type PenEvent } from "./useSketchPen";

const props = defineProps<{ strokes: readonly Stroke[]; blocked: boolean; cannotPublish?: boolean; noteStatus: string; panel: HTMLElement | null }>();
const emit = defineEmits<{ publish: [strokes: readonly Stroke[]] }>();
const sketch = shallowRef(new Sketch(props.strokes));
const clipId = useId();
const surface = ref<SVGSVGElement | null>(null);
const mode = ref<InkMode>("pen");
const erasing = ref(false);
const tool = computed<InkTool>(() => erasing.value ? "erase" : "draw");
let pressureEnabled = false;
let pressureSeen = false;
const status = ref("");
const mouseHint = "This press was reported as mouse input. Choose Mouse or trackpad for fixed-width drawing with input reported as a mouse.";
const notice = computed(() => props.noteStatus || status.value || "Add ink, then Save the note to keep it.");
const nativeUnavailable = "Native pen input is unavailable. Mouse or trackpad mode draws at a fixed width with input reported as a mouse.";
const committed = computed(() => sketch.value.strokes);
const savedPaths = computed(() => paintOrder(committed.value).map(stroke => ({
  d: pathOf(stroke), fill: fillOf(stroke), opacity: opacityOf(stroke),
})));
const paths = computed(() => {
  const draft = sketch.value.draft;
  if (!draft) return savedPaths.value;
  const path = { d: pathOf(draft), fill: fillOf(draft), opacity: opacityOf(draft) };
  const ordered = [...savedPaths.value];
  const foreground = ordered.findIndex(item => item.opacity === 1);
  if (path.opacity < 1 && foreground !== -1) ordered.splice(foreground, 0, path);
  else ordered.push(path);
  return ordered;
});

function pointFor(clientX: number, clientY: number, inverse: DOMMatrix,
  pressure: number | null, paint: Paint, liftWidth?: number) {
  const { x, y } = new DOMPoint(clientX, clientY).matrixTransform(inverse);
  if (x >= 0 && x < WIDTH && y >= 0 && y < HEIGHT) {
    const point = sample(x, y, pressure);
    if (pressureEnabled && pressure !== null) pressureSeen = true;
    point[2] = liftWidth ?? (pressure !== null && pressureEnabled
      ? Math.round(point[2] * paint[1] / DEFAULT_PEN_WIDTH)
      : paint[1]);
    return point;
  }
}

function release(id: number) {
  if (surface.value?.hasPointerCapture(id)) surface.value.releasePointerCapture(id);
}

function finish(id: number, message = "", completed = false) {
  const draft = sketch.value.draft;
  if (!sketch.value.finish(id)) return;
  if (completed && draft) rememberColor(draft[0]);
  status.value = message || (completed && draft && pressureEnabled && !pressureSeen
    ? "Fountain used fixed width because pen pressure was unavailable." : "");
  triggerRef(sketch);
}

function interrupt() {
  const active = sketch.value.active;
  if (active) {
    finish(active.id, "Visible edits kept.");
    if (active.id !== nativeId) release(active.id);
  }
}

onMounted(() => window.addEventListener("blur", interrupt));
onBeforeUnmount(() => {
  paletteOpening = undefined;
  window.removeEventListener("blur", interrupt);
});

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
  const paint = prepareContact();
  const point = inverse && pointFor(event.clientX, event.clientY, inverse, domPressure(event), paint);
  if (!point) return;
  try {
    svg.setPointerCapture(event.pointerId);
  } catch {
    status.value = "Pointer capture unavailable. Try a fresh contact.";
    return;
  }
  if (begin(event.pointerId, selected, point, paint)) event.preventDefault();
  else release(event.pointerId);
}

function move(event: PointerEvent, coalesced = true) {
  const active = sketch.value.active;
  if (active?.id !== event.pointerId) return;
  if (!coalesced && active.outside) return;
  const svg = surface.value;
  const inverse = svg?.getScreenCTM()?.inverse();
  if (!svg || !inverse) {
    interrupt();
    return;
  }
  const events = coalesced ? event.getCoalescedEvents?.() : undefined;
  for (const detail of events?.length ? events : [event]) {
    const { clientX, clientY } = detail;
    const hit = svg.ownerDocument.elementFromPoint(clientX, clientY);
    const point = svg.contains(hit) && pointFor(clientX, clientY, inverse, domPressure(detail), active.paint,
      !coalesced && detail.pressure === 0 ? active.last[2] : undefined);
    if (!point) sketch.value.leave(active.id);
    else if (!append(active.id, point)) return;
  }
  triggerRef(sketch);
}

function domPressure(event: PointerEvent) {
  if (!pressureEnabled || !Number.isFinite(event.pressure) || event.pressure <= 0 || event.pressure > 1) return null;
  // Pointer Events reports 0.5 during contact when pressure is unsupported.
  return event.pressure !== 0.5 || pressureSeen ? event.pressure : null;
}

function prepareContact() {
  pressureSeen = false;
  pressureEnabled = mode.value === "pen" && preferences.value.tool === "Fountain";
  return currentPaint();
}

function begin(id: number, selected: InkTool, point: Point, paint: Paint) {
  if (!sketch.value.begin(id, selected, point, paint)) {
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
  const moved = sketch.value.move(id, point);
  if (active.tool === "draw" && active.count === active.limit) {
    status.value = "Ink limit reached. Lift before drawing again.";
  }
  return moved;
}

// Native and DOM samples share the SVG inverse, ink limits, and undo history.
// DOM pointer IDs are non-negative. The native route owns one contact at a time.
const nativeId = -1;
function nativeEvent(event: PenEvent, inverse: DOMMatrix) {
  if (event.phase === "up") {
    finish(nativeId, "", true);
    return;
  }
  if (event.phase === "cancel") {
    finish(nativeId, "Input canceled. Visible edits kept.");
    return;
  }
  if (event.phase === "outside") {
    sketch.value.leave(nativeId);
    triggerRef(sketch);
    return;
  }
  const active = sketch.value.active;
  if (event.phase === "down" && !active) {
    const paint = prepareContact();
    const point = pointFor(event.x, event.y, inverse, event.pressure, paint);
    if (point) begin(nativeId, event.eraser ? "erase" : tool.value, point, paint);
  } else if (event.phase === "move" && active?.id === nativeId) {
    const point = pointFor(event.x, event.y, inverse, event.pressure, active.paint);
    if (point) append(nativeId, point);
    else sketch.value.leave(nativeId);
    triggerRef(sketch);
  }
}

const nativePen = useSketchPen(surface, () => props.panel, () => !props.blocked && mode.value === "pen",
  nativeEvent, () => finish(nativeId, "Input canceled. Visible edits kept."),
  () => { status.value = nativeUnavailable; });

const paletteOpen = ref(false);
const palette = ref<InstanceType<typeof InkPalette> | null>(null);
const paletteUnavailable = "Couldn’t pause native pen input. Try opening Color again.";
let paletteOpening: Promise<void> | undefined;
async function togglePalette() {
  if (paletteOpen.value || paletteOpening) {
    paletteOpen.value = false;
    paletteOpening = undefined;
    // Hide the controls before GTK can claim their screen area again.
    await nextTick();
    if (!paletteOpening && !paletteOpen.value) nativePen?.resume();
    return;
  }
  if (!nativePen) {
    paletteOpen.value = true;
    return;
  }
  const opening = nativePen.pause();
  paletteOpening = opening;
  try {
    await opening;
    if (paletteOpening === opening) {
      paletteOpen.value = true;
      if (status.value === paletteUnavailable) status.value = "";
    }
  } catch {
    if (paletteOpening === opening) {
      status.value = paletteUnavailable;
      nativePen.resume();
    }
  } finally {
    if (paletteOpening === opening) paletteOpening = undefined;
  }
}

function closePalette() {
  if (!paletteOpen.value) return false;
  void togglePalette();
  palette.value?.focusColor();
  return true;
}

watch(() => props.blocked, blocked => { if (blocked) interrupt(); });

function changeMode(event: Event) {
  interrupt();
  mode.value = (event.target as HTMLSelectElement).value === "mouse" ? "mouse" : "pen";
  if (mode.value === "mouse" && (status.value === mouseHint || status.value === nativeUnavailable)) {
    status.value = "";
  }
}

function selectTool(next: PaintTool | "erase") {
  interrupt();
  erasing.value = next === "erase";
  if (next !== "erase") selectPaint(next);
}

const width = computed(() => currentPaint()[1]);
function changeWidth(event: Event) {
  const value = Number((event.target as HTMLInputElement).value);
  if (Number.isInteger(value) && value >= MIN_PAINT_WIDTH && value <= MAX_PAINT_WIDTH) {
    updateStyle({ width: value });
  }
}

function toolShortcut(event: KeyboardEvent) {
  if (props.blocked || event.defaultPrevented || event.isComposing || event.keyCode === 229
    || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey
    || ["SELECT", "INPUT", "TEXTAREA"].includes((event.target as HTMLElement | null)?.tagName ?? "")) return;
  const key = event.key.toLowerCase();
  if (key !== "d" && key !== "e") return;
  event.preventDefault();
  if (!event.repeat) selectTool(key === "d" ? preferences.value.pen : "erase");
}

defineExpose({ closePalette, interrupt, toolShortcut });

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
      <button v-for="pen in tools" :key="pen" class="control" type="button"
        :aria-keyshortcuts="pen === preferences.pen ? 'D' : undefined"
        :aria-pressed="!erasing && preferences.tool === pen"
        :title="pen === 'Fountain' ? 'Uses pen pressure when available, otherwise fixed width' : undefined"
        @click="selectTool(pen)">{{ pen }}</button>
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
        <option value="pen">Pen only</option>
        <option value="mouse">Mouse or trackpad</option>
      </select>
    </label>
    <label class="sketch-input ink-width">Width
      <input type="range" :min="MIN_PAINT_WIDTH" :max="MAX_PAINT_WIDTH" :value="width"
        :aria-valuetext="`${width / 10} px`" @input="changeWidth" />
      <output>{{ width / 10 }} px</output>
    </label>
    <InkPalette ref="palette" :open="paletteOpen" :mode="mode" @toggle="togglePalette" />
  </fieldset>
  <svg ref="surface" class="sketch-surface" :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
    fill="#182525" role="img" aria-label="Ink drawing surface"
    @pointerdown="!blocked && down($event)" @pointermove="move($event)"
    @pointerup="move($event, false); finish($event.pointerId, '', true); release($event.pointerId)"
    @pointercancel="finish($event.pointerId, 'Input canceled. Visible edits kept.')"
    @lostpointercapture="finish($event.pointerId, 'Pointer capture lost. Visible edits kept.')"
    @dragstart.prevent @contextmenu.prevent>
    <defs>
      <clipPath :id="clipId"><rect :width="WIDTH" :height="HEIGHT" /></clipPath>
    </defs>
    <rect class="sketch-paper" :width="WIDTH" :height="HEIGHT" />
    <path v-for="(path, index) in paths" :key="index" v-bind="path" :clip-path="`url(#${clipId})`" />
  </svg>
  <div class="sketch-actions">
    <button class="primary" type="button" :aria-disabled="blocked || cannotPublish" @click="publish">Add to note</button>
    <div class="sketch-status" role="status" aria-label="Ink note status" :title="notice" tabindex="0">
      <p>{{ notice }}</p>
    </div>
  </div>
  </div>
</template>
