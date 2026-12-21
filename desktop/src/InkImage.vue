<script setup lang="ts">
import { computed, shallowRef, watch } from "vue";
import { HEIGHT, fillOf, isPainted, opacityOf, paintOrder, pathOf, WIDTH, type Stroke } from "./sketch-ink";
import { readInk } from "./read-ink";
import type { SketchTarget } from "./sketch-reference";

const props = defineProps<{ title: string; asset: string; target?: SketchTarget; local?: readonly Stroke[] }>();
const strokes = shallowRef<readonly Stroke[]>();
const state = shallowRef("");
const paths = computed(() => paintOrder(strokes.value ?? []));
watch(() => [props.asset, props.target?.session, props.target?.path, props.target?.revision, props.local] as const,
  async ([asset, session, path, revision, local], _, cleanup) => {
    let current = true;
    cleanup(() => { current = false; });
    strokes.value = local;
    state.value = "";
    if (local) return;
    if (!session || !path || !revision) { state.value = "Ink is unavailable in this note revision."; return; }
    state.value = "Opening ink…";
    try {
      const ink = await readInk({ session, path, revision }, asset, () => current);
      if (!current) return;
      strokes.value = ink;
      state.value = "";
    } catch (error) {
      if (current) state.value = error === "sketch_not_linked"
        ? "Save the note before reopening this ink."
        : "Could not open this ink for the current note revision.";
    }
  }, { immediate: true });
</script>

<template>
  <svg v-if="strokes" class="ink-image" :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
    role="img" :aria-label="title" fill="#182525">
    <path v-for="(stroke, index) in paths" :key="index" :d="pathOf(stroke)" :fill="isPainted(stroke) ? fillOf(stroke) : undefined"
      :opacity="isPainted(stroke) ? opacityOf(stroke) : undefined" />
  </svg>
  <span v-else class="ink-image-status" role="status">{{ state }}</span>
</template>
