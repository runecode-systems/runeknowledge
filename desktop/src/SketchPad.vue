<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, triggerRef, useId, watch } from "vue";
import { DEFAULT_PEN_WIDTH, HEIGHT, WIDTH, MIN_PAINT_WIDTH, MAX_PAINT_WIDTH, Sketch, sample, fillOf, opacityOf, paintOrder,
  pathOf, toolFor, type InkMode, type InkTool, type Paint, type Point, type Stroke } from "./sketch-ink";
import { currentPaint, preferences, rememberColor, selectPaint, tools, updateStyle, type PaintTool } from "./ink-preferences";
import InkPalette from "./InkPalette.vue";
import { bindingEnabled, createPenButtonController, type InkActionHandlers, type InkPosition, type SideEvent } from "./pen-buttons";
import { inkSettingsOpen, penBindings, verifiedPen } from "./ink-button-preferences";
import { geometry, useSketchPen, type PenEvent } from "./useSketchPen";

const props = defineProps<{ strokes: readonly Stroke[]; blocked: boolean; cannotPublish?: boolean; noteStatus: string; panel: HTMLElement | null }>();
const emit = defineEmits<{ publish: [strokes: readonly Stroke[]] }>();
const sketch = shallowRef(new Sketch(props.strokes));
const clipId = useId();
const surface = ref<SVGSVGElement | null>(null);
const mode = ref<InkMode>("pen");
const temporaryErase = ref(false);
const erasing = ref(false);
const tool = computed<InkTool>(() => (erasing.value || temporaryErase.value) ? "erase" : "draw");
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

function interruptStroke() {
  const active = sketch.value.active;
  if (active) {
    finish(active.id, "Visible edits kept.");
    if (active.id !== nativeId) release(active.id);
  }
}

function interrupt() {
  interruptStroke();
  penButtons.cancel();
  restartNativeStroke = false;
  if (floatingPalette.value) void closePalette();
}

function visibilityChanged() {
  const active = sketch.value.active;
  // The native route handles document visibility in useSketchPen.
  if (window.document.hidden && active && active.id !== nativeId) interruptStroke();
}

onMounted(() => {
  window.addEventListener("blur", interrupt);
  window.document.addEventListener("visibilitychange", visibilityChanged);
  window.addEventListener("pointerdown", dismissOutside, true);
  window.addEventListener("resize", dismissFloating);
  window.addEventListener("scroll", dismissOnScroll, true);
});
onBeforeUnmount(() => {
  paletteOpening = undefined;
  window.removeEventListener("blur", interrupt);
  window.document.removeEventListener("visibilitychange", visibilityChanged);
  window.removeEventListener("pointerdown", dismissOutside, true);
  window.removeEventListener("resize", dismissFloating);
  window.removeEventListener("scroll", dismissOnScroll, true);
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
let restartNativeStroke = false;

const inkActions: InkActionHandlers = {
  undo() {
    interruptStroke();
    restartNativeStroke = false;
    history(false);
  },
  toggleHighlighter() {
    selectTool(preferences.value.tool === "Highlighter" ? preferences.value.pen : "Highlighter");
  },
  openPalette(position) {
    void openPalette(position, true);
  },
  temporaryErase(active) {
    if (sketch.value.active?.id === nativeId && nativeStrokeTool !== "erase-end") {
      finish(nativeId);
      restartNativeStroke = true;
    }
    temporaryErase.value = active;
  },
};
const penButtons = createPenButtonController(inkActions);
let nativeStrokeTool: InkTool | "erase-end" = "draw";

function sideEvent(event: SideEvent) {
  if (event.phase === "cancel" || event.phase === "unavailable") {
    penButtons.cancel();
    restartNativeStroke = false;
    dismissFloating();
    if (event.phase === "unavailable") {
      verifiedPen.value = undefined;
      status.value = "Pen buttons unavailable. Detect buttons again in Settings → Ink.";
    }
  } else if (event.phase === "move") {
    penButtons.move(event);
  } else if ("source" in event) {
    const pen = verifiedPen.value;
    if (pen?.source !== event.source || pen.name !== event.name) return;
    const binding = penBindings.value[pen.buttons.indexOf(event.button)];
    if (!binding) return;
    if (event.phase === "down") penButtons.down(event.button, binding, event);
    else penButtons.up(event.button, event);
  }
}
function cancelNative() {
  finish(nativeId, "Input canceled. Visible edits kept.");
  penButtons.cancel();
  restartNativeStroke = false;
}

function nativeEvent(event: PenEvent, inverse: DOMMatrix) {
  if (event.phase === "up") {
    restartNativeStroke = false;
    finish(nativeId, "", true);
    return;
  }
  if (event.phase === "cancel") {
    cancelNative();
    return;
  }
  if (event.phase === "outside") {
    sketch.value.leave(nativeId);
    triggerRef(sketch);
    return;
  }
  const active = sketch.value.active;
  if (event.phase === "down" && !active) {
    if (!event.eraser) penButtons.beforeTip();
    restartNativeStroke = false;
    const selected = event.eraser ? "erase" : tool.value;
    nativeStrokeTool = event.eraser ? "erase-end" : selected;
    const paint = prepareContact();
    const point = pointFor(event.x, event.y, inverse, event.pressure, paint);
    if (point) begin(nativeId, selected, point, paint);
  } else if (event.phase === "move" && restartNativeStroke) {
    const paint = prepareContact();
    const point = pointFor(event.x, event.y, inverse, event.pressure, paint);
    if (point) {
      restartNativeStroke = false;
      nativeStrokeTool = tool.value;
      begin(nativeId, nativeStrokeTool, point, paint);
    }
  } else if (event.phase === "move" && active?.id === nativeId) {
    const point = pointFor(event.x, event.y, inverse, event.pressure, active.paint);
    if (point) append(nativeId, point);
    else sketch.value.leave(nativeId);
    triggerRef(sketch);
    triggerRef(sketch);
  }
}

const nativePen = useSketchPen(surface, () => props.panel,
  () => !props.blocked && !inkSettingsOpen.value && mode.value === "pen",
  nativeEvent, cancelNative,
  () => { status.value = nativeUnavailable; },
  {
    mode: () => {
      const pen = verifiedPen.value;
      if (!pen) return;
      const buttons = pen.buttons.filter((_, slot) => {
        const binding = penBindings.value[slot];
        return binding && bindingEnabled(binding);
      });
      if (buttons.length) return { mode: "bound", source: pen.source, buttons };
    },
    receive: sideEvent,
    reset: dismissFloating,
  });

const paletteOpen = ref(false);
const rail = ref<HTMLElement | null>(null);
const railSlot = ref<HTMLElement | null>(null);
const floatingPalette = ref<{ left: string; top: string; maxWidth: string; maxHeight: string }>();
const slotHeight = ref<string>();
const palette = ref<InstanceType<typeof InkPalette> | null>(null);
const paletteUnavailable = "Couldn’t pause native pen input. Try opening Color again.";
let paletteOpening: Promise<boolean> | undefined;

async function closePalette() {
  paletteOpen.value = false;
  floatingPalette.value = undefined;
  slotHeight.value = undefined;
  paletteOpening = undefined;
  await nextTick();
  // Hide the controls before GTK can claim their screen area again.
  if (!paletteOpening && !paletteOpen.value) {
    nativePen?.resume();
  }
}

function dismissFloating() {
  if (floatingPalette.value) void closePalette();
}

function dismissOutside(event: PointerEvent) {
  if (!rail.value?.contains(event.target as Node)) dismissFloating();
}

function dismissOnScroll(event: Event) {
  if (!rail.value?.contains(event.target as Node)) dismissFloating();
}

function dismissPalette() {
  if (!paletteOpen.value && !paletteOpening) return false;
  void closePalette();
  palette.value?.focusColor();
  return true;
}

async function openPalette(position?: InkPosition, watchProximity = false) {
  if (props.blocked || inkSettingsOpen.value || paletteOpen.value || paletteOpening) return;
  if (position) {
    const paper = surface.value && geometry(surface.value)?.bounds;
    const slot = railSlot.value?.getBoundingClientRect();
    if (!paper || !slot || position.x < paper.left || position.x >= paper.right ||
        position.y < paper.top || position.y >= paper.bottom) return;
    const width = Math.min(360, paper.right - paper.left);
    const height = Math.min(250, paper.bottom - paper.top);
    const left = Math.max(paper.left, Math.min(position.x + 12, paper.right - width));
    const top = Math.max(paper.top, Math.min(position.y + 12, paper.bottom - height));
    slotHeight.value = `${slot.height}px`;
    floatingPalette.value = {
      left: `${left - slot.left}px`, top: `${top - slot.top}px`,
      maxWidth: `${width}px`, maxHeight: `${height}px`,
    };
  }
  const opening = nativePen?.pause(watchProximity);
  if (opening) {
    paletteOpening = opening;
    try {
      if (!await opening) {
        if (paletteOpening === opening) void closePalette();
        return;
      }
    } catch {
      if (paletteOpening === opening) {
        status.value = paletteUnavailable;
        void closePalette();
      }
      return;
    }
    if (paletteOpening !== opening) return;
    paletteOpening = undefined;
  }
  paletteOpen.value = true;
  if (status.value === paletteUnavailable) status.value = "";
  if (position) {
    await nextTick();
    if (floatingPalette.value) rail.value?.focus({ preventScroll: true });
  }
}

function togglePalette() {
  if (paletteOpen.value || paletteOpening) void closePalette();
  else void openPalette();
}

watch([() => props.blocked, inkSettingsOpen], ([blocked, settings]) => {
  if (!blocked && !settings) return;
  interrupt();
  if (paletteOpen.value || paletteOpening) void closePalette();
}, { flush: "sync" });

function changeMode(event: Event) {
  interrupt();
  mode.value = (event.target as HTMLSelectElement).value === "mouse" ? "mouse" : "pen";
  if (mode.value === "mouse" && (status.value === mouseHint || status.value === nativeUnavailable)) {
    status.value = "";
  }
}

function selectTool(next: PaintTool | "erase") {
  interruptStroke();
  penButtons.cancel();
  restartNativeStroke = false;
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
  if (key === "p") {
    event.preventDefault();
    if (event.repeat) return;
    if (!dismissPalette()) {
      const paper = surface.value && geometry(surface.value)?.bounds;
      if (paper) void openPalette({ x: paper.left, y: paper.top });
    }
    return;
  }
  if (key !== "d" && key !== "e") return;
  event.preventDefault();
  if (!event.repeat) selectTool(key === "d" ? preferences.value.pen : "erase");
}

defineExpose({ dismissPalette, interrupt, toolShortcut });

function history(redo: boolean) {
  if (props.blocked || sketch.value.active) return;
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
  <div ref="railSlot" class="ink-rail-slot" :style="{ height: slotHeight }">
  <fieldset ref="rail" class="sketch-tools" aria-label="Ink tools" tabindex="-1" :disabled="blocked"
    :class="{ 'ink-tools-at-tip': paletteOpen && floatingPalette }" :style="paletteOpen ? floatingPalette : undefined">
    <div class="sketch-tool-group" role="group" aria-label="Ink tool">
      <button v-for="pen in tools" :key="pen" class="control" type="button"
        :aria-keyshortcuts="pen === preferences.pen ? 'D' : undefined"
        :aria-pressed="tool === 'draw' && preferences.tool === pen"
        :title="pen === 'Fountain' ? 'Uses pen pressure when available, otherwise fixed width' : undefined"
        @click="selectTool(pen)">{{ pen }}</button>
      <button class="control" type="button" aria-keyshortcuts="E" :aria-pressed="tool === 'erase'"
        @click="selectTool('erase')">Erase <kbd aria-hidden="true">E</kbd></button>
    </div>
    <div class="sketch-tool-group" role="group" aria-label="Stroke history">
      <button class="control" type="button" aria-label="Undo stroke" :disabled="!!sketch.active || !sketch.past.length"
        @click="inkActions.undo()">Undo</button>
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
  </div>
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
