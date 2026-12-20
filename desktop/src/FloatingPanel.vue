<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { adjustInkBox, fitInkBox, startInkBox, type Corner, type InkBox } from "./ink-window";

defineOptions({ inheritAttrs: false });
const props = defineProps<{
  id: string;
  title: string;
  host?: HTMLElement | null;
  anchor?: { left: number; top: number; bottom: number };
  setElement: (element: HTMLElement | null) => void;
}>();
const emit = defineEmits<{ close: []; geometryStart: [] }>();
const size = ref({ width: window.innerWidth, height: window.innerHeight });
const box = ref(startInkBox(props.anchor ?? { left: 36, top: 50, bottom: 96 }, size.value.width, size.value.height));
const expanded = ref(false);
const visibleBox = computed(() => expanded.value
  ? { x: 0, y: 0, width: size.value.width, height: size.value.height }
  : box.value);
const geometry = computed(() => ({
  left: `${visibleBox.value.x}px`, top: `${visibleBox.value.y}px`,
  width: `${visibleBox.value.width}px`, height: `${visibleBox.value.height}px`,
}));

let drag: { pointer: number; x: number; y: number; box: InkBox; corner?: Corner; element: HTMLElement } | undefined;
function start(event: PointerEvent, corner?: Corner) {
  if (expanded.value || drag || event.button !== 0 || (event.target as HTMLElement).closest?.("button")) return;
  const element = event.currentTarget as HTMLElement;
  event.preventDefault();
  emit("geometryStart");
  element.setPointerCapture(event.pointerId);
  drag = { pointer: event.pointerId, x: event.clientX, y: event.clientY, box: box.value, corner, element };
}
function move(event: PointerEvent) {
  if (!drag || event.pointerId !== drag.pointer) return;
  box.value = adjustInkBox(drag.box, size.value.width, size.value.height, event.clientX - drag.x, event.clientY - drag.y, drag.corner);
}
function stop(event?: PointerEvent) {
  if (!drag || (event && drag.pointer !== event.pointerId)) return;
  const { element, pointer } = drag;
  drag = undefined;
  if (element.hasPointerCapture(pointer)) element.releasePointerCapture(pointer);
}
function resize() {
  stop();
  emit("geometryStart");
  size.value = { width: window.innerWidth, height: window.innerHeight };
  box.value = fitInkBox(box.value, size.value.width, size.value.height);
}
function expand() {
  stop();
  emit("geometryStart");
  expanded.value = !expanded.value;
}
function keyboardGeometry(event: KeyboardEvent, corner?: Corner) {
  const deltas = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as const;
  const delta = deltas[event.key as keyof typeof deltas];
  if (!delta || expanded.value || event.target !== event.currentTarget) return;
  event.preventDefault();
  emit("geometryStart");
  const step = event.shiftKey ? 32 : 8;
  box.value = adjustInkBox(box.value, size.value.width, size.value.height, step * delta[0], step * delta[1], corner);
}
onMounted(() => window.addEventListener("resize", resize));
onBeforeUnmount(() => { stop(); window.removeEventListener("resize", resize); });
</script>

<template>
  <Teleport :to="host ?? 'body'" :disabled="!host">
    <section v-bind="$attrs" :id="id" :ref="element => setElement(element as HTMLElement | null)" :style="geometry"
      class="floating-panel" :class="{ 'floating-panel-expanded': expanded }"
      tabindex="-1" role="dialog" :aria-label="title">
      <div class="floating-panel-header" @pointerdown="start($event)" @pointermove="move"
        @pointerup="stop" @pointercancel="stop" @lostpointercapture="stop">
        <div class="floating-panel-grip" :tabindex="expanded ? -1 : 0" role="group"
          aria-label="Move window with the arrow keys" @keydown="keyboardGeometry($event)">{{ title }}</div>
        <button type="button" class="control" :aria-pressed="expanded" @click="expand">{{ expanded ? 'Restore' : 'Expand' }}</button>
        <button type="button" class="control" @click="emit('close')">Close</button>
      </div>
      <div class="floating-panel-body"><slot /></div>
      <template v-if="!expanded">
        <span v-for="corner in (['nw', 'ne', 'sw', 'se'] as const)" :key="corner"
          :class="['floating-panel-corner', 'floating-panel-' + corner]" :tabindex="corner === 'se' ? 0 : -1"
          role="group" aria-label="Resize window with the arrow keys"
          @pointerdown="start($event, corner)" @pointermove="move" @pointerup="stop"
          @pointercancel="stop" @lostpointercapture="stop" @keydown="keyboardGeometry($event, corner)" />
      </template>
    </section>
  </Teleport>
</template>

<style>
.floating-panel {
  position: fixed;
  z-index: 30;
  display: flex;
  flex-direction: column;
  box-sizing: border-box;
  margin: 0;
  padding: 0;
  background: var(--surface-canvas);
  border: 1px solid var(--border);
  border-radius: .5rem;
  box-shadow: 0 .75rem 2rem #0005;
}
.floating-panel:focus-within { z-index: 31; }
.floating-panel-expanded { border-radius: 0; }
.floating-panel-header {
  display: flex;
  align-items: center;
  gap: .4rem;
  padding: .45rem .65rem;
  border-bottom: 1px solid var(--border);
  cursor: move;
  user-select: none;
  touch-action: none;
}
.floating-panel-expanded .floating-panel-header { cursor: default; }
.floating-panel-grip { flex: 1; min-width: 0; text-overflow: ellipsis; white-space: nowrap; overflow: hidden; font-weight: 600; }
.floating-panel-body { display: flex; flex-direction: column; flex: 1; min-height: 0; overflow: auto; padding: .65rem; }
.floating-panel-corner { position: absolute; width: .9rem; height: .9rem; touch-action: none; }
.floating-panel-nw { top: 0; left: 0; cursor: nwse-resize; }
.floating-panel-ne { top: 0; right: 0; cursor: nesw-resize; }
.floating-panel-sw { bottom: 0; left: 0; cursor: nesw-resize; }
.floating-panel-se { bottom: 0; right: 0; cursor: nwse-resize; border-right: 3px double var(--border); border-bottom: 3px double var(--border); }
:where(main):not(.keyboard-focus) :is(.floating-panel-grip, .floating-panel-corner):focus { outline: none; }
</style>
