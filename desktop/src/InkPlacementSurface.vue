<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from "vue";
import InkIcon from "./InkIcon.vue";
import { inkPlacementLines, inkTextBoundary, placementProblem, placementWords, type InkPlacementLine, type InkPosition, type InkRange } from "./ink-placement";

const props = defineProps<{ source: string; caret: number }>();
const emit = defineEmits<{ place: [target: InkPosition]; cancel: [] }>();
const root = ref<HTMLElement | null>(null);
const lines = computed(() => inkPlacementLines(props.source));
const offset = ref(props.caret);
const hint = shallowRef<{ target: InkPosition; boxes: readonly DOMRect[] }>();
const problem = ref("");
let keyboardStart: number | undefined;
let contact: { pointer: number; x: number; y: number; start: number; word?: InkRange; moved: boolean } | undefined;
const styles = computed(() => hint.value?.boxes.map(box => ({
  left: `${box.left}px`, top: `${box.top}px`, width: `${Math.max(2, box.width)}px`, height: `${Math.max(12, box.height)}px`,
})) ?? []);
const announce = computed(() => {
  if (problem.value) return problem.value;
  const target = hint.value?.target;
  return target && target.from !== target.to
    ? `Attach ink to “${props.source.slice(target.from, target.to)}”.`
    : "Choose a text position, click a word, or drag to select words. Enter places at the cursor; Esc cancels.";
});

function domRange(span: HTMLElement, from: number, to: number) {
  const text = span.firstChild;
  if (!text || text.nodeType !== 3 || !span.ownerDocument.createRange) return;
  const range = span.ownerDocument.createRange();
  const start = Number(span.dataset.inkFrom);
  range.setStart(text, from - start);
  range.setEnd(text, to - start);
  return range;
}

function rectangles({ from, to }: InkRange): DOMRect[] {
  const surface = root.value;
  const spans = surface?.querySelectorAll<HTMLElement>("[data-ink-text]");
  if (!surface || !spans) return [];
  const boxes: DOMRect[] = [];
  for (const span of spans) {
    const start = Number(span.dataset.inkFrom);
    const end = Number(span.dataset.inkTo);
    if (from === to) {
      if (start <= from && from <= end) {
        const box = domRange(span, from, from)?.getBoundingClientRect();
        if (box?.height) return [box];
      }
    } else if (start < to && end > from) {
      const visible = domRange(span, Math.max(from, start), Math.min(to, end));
      if (visible) boxes.push(...Array.from(visible.getClientRects()));
    }
  }
  if (from !== to) return boxes;
  for (const row of surface.querySelectorAll<HTMLElement>("[data-ink-line]")) {
    if (Number(row.dataset.inkLine) === from && Number(row.dataset.inkEnd) === from) {
      const box = row.getBoundingClientRect?.();
      if (box) return [new DOMRect(box.left, box.top, 0, box.height)];
    }
  }
  return [];
}

function caretAt(event: PointerEvent) {
  const surface = root.value;
  if (!surface) return;
  const doc = surface.ownerDocument;
  const target = doc.elementFromPoint?.(event.clientX, event.clientY) ?? event.target as Element;
  const row = target?.closest?.<HTMLElement>("[data-ink-line]");
  if (!row || !surface.contains(row)) return;
  const line = lines.value[Number(row.dataset.inkIndex)];
  if (!line) return;
  if (target.closest?.("[data-ink-existing]")) return { line, existing: true, at: line.from };
  const position = doc.caretPositionFromPoint?.(event.clientX, event.clientY);
  const range = !position ? doc.caretRangeFromPoint?.(event.clientX, event.clientY) : null;
  const node = position?.offsetNode ?? range?.startContainer;
  const local = position?.offset ?? range?.startOffset;
  const textSpan = node?.nodeType === 3 ? node.parentElement : null;
  if (!textSpan?.hasAttribute("data-ink-text") || !row.contains(textSpan) || local === undefined) {
    const box = row.getBoundingClientRect?.();
    const atStart = node === row && local === 0 || !!box && event.clientX <= box.left + 2;
    return { line, at: atStart ? line.from : line.to };
  }
  const start = Number(textSpan.dataset.inkFrom);
  const end = Number(textSpan.dataset.inkTo);
  const at = inkTextBoundary(props.source, Math.max(start, Math.min(start + local, end)), true);
  const word = placementWords(line).find(word => word.from <= at && at <= word.to &&
    rectangles(word).some(rect => rect.left <= event.clientX && event.clientX < rect.right
      && rect.top <= event.clientY && event.clientY < rect.bottom));
  return { line, at, word };
}

function indicate(range: InkRange, event?: PointerEvent) {
  problem.value = placementProblem(props.source, lines.value, range) ?? "";
  const boxes = rectangles(range);
  const box = boxes.at(-1) ?? root.value?.getBoundingClientRect?.();
  const anchor = box ? { left: box.left, top: box.top, bottom: box.bottom } :
    { left: event?.clientX ?? 36, top: event?.clientY ?? 50, bottom: event?.clientY ?? 50 };
  const target = { ...range, anchor };
  hint.value = { target, boxes };
  return target;
}

function pointerMove(event: PointerEvent) {
  if (contact && event.pointerId !== contact.pointer) return;
  const hit = caretAt(event);
  if (!hit || hit.existing) {
    hint.value = undefined;
    problem.value = hit?.existing ? "Choose text outside the existing ink." : "Choose a position inside this note.";
    return;
  }
  if (contact && (contact.moved || Math.hypot(event.clientX - contact.x, event.clientY - contact.y) >= 4)) {
    contact.moved = true;
    const from = Math.min(contact.word?.from ?? contact.start, hit.word?.from ?? hit.at);
    const to = Math.max(contact.word?.to ?? contact.start, hit.word?.to ?? hit.at);
    indicate({ from, to }, event);
  } else {
    indicate(hit.word ?? { from: hit.at, to: hit.at }, event);
  }
}

function pointerDown(event: PointerEvent) {
  if (event.button !== 0 || contact) return;
  const hit = caretAt(event);
  if (!hit || hit.existing) return;
  event.preventDefault();
  root.value?.focus({ preventScroll: true });
  root.value?.setPointerCapture(event.pointerId);
  contact = { pointer: event.pointerId, x: event.clientX, y: event.clientY, start: hit.at, word: hit.word, moved: false };
  pointerMove(event);
}

function clearContact(event?: PointerEvent) {
  if (!contact || (event && contact.pointer !== event.pointerId)) return;
  const { pointer } = contact;
  contact = undefined;
  if (root.value?.hasPointerCapture(pointer)) root.value.releasePointerCapture(pointer);
}

function pointerUp(event: PointerEvent) {
  if (contact?.pointer !== event.pointerId) return;
  pointerMove(event);
  clearContact(event);
  if (hint.value && !problem.value) emit("place", hint.value.target);
}

function keyboard(event: KeyboardEvent) {
  if (event.isComposing) return;
  if (event.key === "Escape") { event.preventDefault(); emit("cancel"); return; }
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  const current = offset.value;
  if (event.key === "Enter") {
    event.preventDefault();
    const start = keyboardStart ?? current;
    const target = indicate({ from: Math.min(start, current), to: Math.max(start, current) });
    if (!problem.value) emit("place", target);
    return;
  }
  let at = current;
  if (event.key === "ArrowLeft") at--;
  else if (event.key === "ArrowRight") at++;
  else {
    const index = lines.value.findIndex(line => line.from <= current && current <= line.to);
    const line = lines.value[index];
    if (!line) return;
    if (event.key === "Home") at = line.from;
    else if (event.key === "End") at = line.to;
    else if (event.key === "ArrowUp" || event.key === "ArrowDown") {
      const row = lines.value[index + (event.key === "ArrowUp" ? -1 : 1)];
      if (row) at = Math.min(row.to, row.from + current - line.from);
    } else return;
  }
  event.preventDefault();
  offset.value = Math.min(props.source.length, Math.max(0, inkTextBoundary(props.source, at, at >= current)));
  keyboardStart = event.shiftKey ? keyboardStart ?? current : undefined;
  const start = keyboardStart ?? offset.value;
  indicate({ from: Math.min(start, offset.value), to: Math.max(start, offset.value) });
}

function scroll() {
  hint.value = undefined;
}
onMounted(async () => {
  root.value?.focus({ preventScroll: true });
  window.addEventListener("scroll", scroll, true);
  window.addEventListener("resize", scroll);
  await nextTick();
  if (root.value) indicate({ from: offset.value, to: offset.value });
});
onBeforeUnmount(() => {
  clearContact();
  window.removeEventListener("scroll", scroll, true);
  window.removeEventListener("resize", scroll);
});
</script>

<template>
  <div class="ink-placement" ref="root" tabindex="0" role="region" aria-label="Place ink in Markdown"
    @pointerdown="pointerDown" @pointermove="pointerMove" @pointerup="pointerUp"
    @pointercancel="clearContact" @lostpointercapture="clearContact" @keydown.stop="keyboard">
    <div class="ink-placement-notice" role="status" :title="announce">{{ announce }}</div>
    <div v-for="(row, index) in lines" :key="row.from" class="ink-placement-line"
      :data-ink-line="row.from" :data-ink-end="row.to" :data-ink-index="index">
      <template v-for="part in row.parts" :key="part.from">
        <span v-if="part.ink" class="ink-placement-existing" data-ink-existing>
          <span v-if="part.ink.anchor">{{ part.ink.anchor }}</span><InkIcon /> {{ part.ink.title }}
        </span><span v-else data-ink-text :data-ink-from="part.from" :data-ink-to="part.to">{{ part.text }}</span>
      </template>
    </div>
    <span v-for="(style, index) in styles" :key="index" aria-hidden="true" :style="style"
      :class="['ink-placement-highlight', { 'ink-placement-point': hint?.target.from === hint?.target.to,
        'ink-placement-invalid': problem }]" />
  </div>
</template>

<style>
.ink-placement { position: relative; cursor: crosshair; user-select: none; touch-action: pan-y; }
/* Hover feedback must not move the line we just hit-tested, even in a narrow split. */
.ink-placement-notice {
  block-size: 1.25rem;
  line-height: 1.25rem;
  margin-bottom: .4rem;
  color: var(--text-muted);
  font-size: .88rem;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.ink-placement-line { font-family: monospace; line-height: 1.5; min-height: 1.5em; white-space: pre-wrap; overflow-wrap: anywhere; }
.ink-placement-existing { border: 1px solid var(--border); border-radius: .2rem; padding: 0 .2rem; cursor: not-allowed; }
.ink-placement-highlight {
  position: fixed;
  pointer-events: none;
  border: 1px solid var(--selection-marker);
  background: color-mix(in srgb, var(--selection-marker) 20%, transparent);
  border-radius: .2rem;
  z-index: 10;
}
.ink-placement-point { border-radius: 0; background: var(--selection-marker); }
.ink-placement-invalid { border-style: dashed; background: transparent; }
</style>
