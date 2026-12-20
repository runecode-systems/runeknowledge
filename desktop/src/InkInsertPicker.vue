<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import InkIcon from "./InkIcon.vue";

const props = defineProps<{ host?: HTMLElement | null; x: number; y: number }>();
const emit = defineEmits<{ choose: []; cancel: [] }>();
const option = ref<HTMLButtonElement | null>(null);
const wheel = 106;
const viewport = ref({ width: window.innerWidth, height: window.innerHeight });
const left = computed(() => Math.max(4, Math.min(props.x - wheel / 2, viewport.value.width - wheel - 4)));
const top = computed(() => Math.max(4, Math.min(props.y - wheel / 2, viewport.value.height - wheel - 4)));
function resize() { viewport.value = { width: window.innerWidth, height: window.innerHeight }; }
onMounted(() => {
  window.addEventListener("resize", resize);
  option.value?.focus({ preventScroll: true });
});
onBeforeUnmount(() => window.removeEventListener("resize", resize));
function dismiss(event: KeyboardEvent) {
  if (event.key !== "Escape") return;
  event.preventDefault();
  event.stopPropagation();
  emit("cancel");
}
</script>

<template>
  <Teleport :to="host ?? 'body'" :disabled="!host">
    <div class="ink-picker-dismiss" aria-hidden="true" @click.self="emit('cancel')" />
    <div class="ink-picker" role="dialog" aria-label="Insert into note"
      :style="{ left: left + 'px', top: top + 'px' }" @keydown="dismiss" @focusin.stop>
      <button ref="option" type="button" class="control ink-picker-option" aria-label="Ink" @click="emit('choose')">
        <InkIcon /> Ink
      </button>
    </div>
  </Teleport>
</template>

<style>
.ink-picker-dismiss { position: fixed; inset: 0; z-index: 32; }
.ink-picker {
  position: fixed;
  z-index: 33;
  inline-size: 106px;
  block-size: 106px;
  border: 1px solid var(--border);
  border-radius: 50%;
  display: grid;
  place-items: center;
  background: var(--surface-canvas);
  box-shadow: 0 .6rem 1.5rem #0004;
}
.ink-picker-option { display: inline-flex; align-items: center; gap: .3rem; }
</style>
