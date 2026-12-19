<script setup lang="ts">
import { computed, ref, shallowRef, triggerRef, watch } from "vue";
import { HEIGHT, WIDTH, Sketch, sample, strokePath, toolFor, type InkMode, type InkTool, type Stroke } from "./sketch-ink";

const props = defineProps<{ strokes: readonly Stroke[]; blocked: boolean }>();
const emit = defineEmits<{ publish: [strokes: readonly Stroke[]] }>();
const sketch = shallowRef(new Sketch(props.strokes));
const surface = ref<SVGSVGElement | null>(null);
const mode = ref<InkMode>("pen");
const tool = ref<InkTool>("draw");
const status = ref("");
const committed = computed(() => sketch.value.strokes);
const paths = computed(() => committed.value.map(strokePath));
const draftPath = computed(() => strokePath(sketch.value.active?.points ?? []));

function pointFor(event: PointerEvent, inverse: DOMMatrix, previousWidth?: number) {
  const { x, y } = new DOMPoint(event.clientX, event.clientY).matrixTransform(inverse);
  if (Number.isFinite(x) && Number.isFinite(y)) {
    return sample(x, y, mode.value === "pen" ? event.pressure : 0, previousWidth);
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
    release(active.id);
  }
}

function down(event: PointerEvent) {
  const selected = toolFor(event, mode.value, tool.value);
  const svg = surface.value;
  if (!svg || !selected || sketch.value.active) return;
  const inverse = svg.getScreenCTM()?.inverse();
  const point = inverse && pointFor(event, inverse);
  if (!point) return;
  try {
    svg.setPointerCapture(event.pointerId);
  } catch {
    status.value = "Pointer capture unavailable. Try a fresh contact.";
    return;
  }
  if (!sketch.value.begin(event.pointerId, selected, point)) {
    release(event.pointerId);
    status.value = "Sketch limit reached. Erase a stroke to make room.";
    return;
  }
  event.preventDefault();
  status.value = "";
  triggerRef(sketch);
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
    const point = pointFor(detail, inverse, active.last[2]);
    if (point) sketch.value.move(event.pointerId, point);
    if (active.tool === "draw" && active.points.length === active.limit) {
      finish(active.id, "Stroke limit reached. Lift and start a new stroke.");
      release(active.id);
      return;
    }
  }
  triggerRef(sketch);
}

watch(() => props.blocked, blocked => { if (blocked) interrupt(); });

function changeMode(event: Event) {
  interrupt();
  mode.value = (event.target as HTMLSelectElement).value === "mouse" ? "mouse" : "pen";
}

function history(redo: boolean) {
  if (redo) sketch.value.redo();
  else sketch.value.undo();
  triggerRef(sketch);
}

function publish(event: MouseEvent) {
  if (!props.blocked) {
    (event?.currentTarget as HTMLButtonElement | undefined)?.focus({ preventScroll: true });
    interrupt();
    emit("publish", sketch.value.strokes);
  }
}
</script>

<template>
  <fieldset :disabled="blocked">
    <legend>Sketch tools</legend>
    <div class="modes">
      <label>Input <select :value="mode" @change="changeMode">
        <option value="pen">Pen only</option>
        <option value="mouse">Mouse or trackpad</option>
      </select></label>
      <button class="control" type="button" :aria-pressed="tool === 'draw'"
        @click="interrupt(); tool = 'draw'">Draw</button>
      <button class="control" type="button" :aria-pressed="tool === 'erase'"
        @click="interrupt(); tool = 'erase'">Erase stroke</button>
      <button class="control" type="button" :disabled="!!sketch.active || !sketch.past.length"
        @click="history(false)">Undo stroke</button>
      <button class="control" type="button" :disabled="!!sketch.active || !sketch.future.length"
        @click="history(true)">Redo stroke</button>
    </div>
  </fieldset>
  <svg ref="surface" class="sketch-surface" :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
    fill="#182525" role="img" aria-label="Sketch drawing surface"
    @pointerdown="!blocked && down($event)" @pointermove="move($event)"
    @pointerup="move($event, false); finish($event.pointerId); release($event.pointerId)"
    @pointercancel="finish($event.pointerId, 'Input canceled. Visible edits kept.')"
    @lostpointercapture="finish($event.pointerId, 'Pointer capture lost. Visible edits kept.')"
    @contextmenu.prevent>
    <path v-for="(path, index) in paths" :key="index" :d="path" />
    <path :d="draftPath" />
  </svg>
  <p v-if="status" role="status">{{ status }}</p>
  <button class="primary" type="button" :aria-disabled="blocked" @click="publish">Publish sketch</button>
</template>
