<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";

const props = defineProps<{
  path: string;
  paths: readonly string[];
  disabled: boolean;
  split: (path: string, current: string, listing: readonly string[]) => void;
}>();

const stage = ref<"closed" | "actions" | "picker">("closed");
const query = ref("");
const trigger = ref<HTMLButtonElement | null>(null);
const splitButton = ref<HTMLButtonElement | null>(null);
const input = ref<HTMLInputElement | null>(null);
let mounted = true;
onBeforeUnmount(() => { mounted = false; });

const limit = 50;
const matches = computed(() => {
  const filter = query.value;
  const phrase = filter.toLowerCase();
  const exact = filter !== props.path && props.paths.includes(filter) ? filter : undefined;
  const paths = exact === undefined ? [] : [exact];
  for (const path of props.paths) {
    if (path !== props.path && path !== exact && path.toLowerCase().includes(phrase)) paths.push(path);
    if (paths.length > limit) break;
  }
  return paths;
});

function close(restoreFocus = true) {
  stage.value = "closed";
  if (restoreFocus && !props.disabled) trigger.value?.focus({ preventScroll: true });
}

watch(() => props.disabled, disabled => {
  if (disabled) close(false);
}, { flush: "sync" });

async function toggle() {
  if (!mounted || props.disabled) return;
  if (stage.value !== "closed") return close();
  const active = trigger.value?.ownerDocument.activeElement;
  stage.value = "actions";
  await nextTick();
  if (stage.value === "actions" && trigger.value?.ownerDocument.activeElement === active) {
    splitButton.value?.focus({ preventScroll: true });
  }
}

async function showPicker() {
  if (!mounted || props.disabled || stage.value !== "actions") return;
  query.value = "";
  stage.value = "picker";
  await nextTick();
  if (stage.value === "picker") input.value?.focus({ preventScroll: true });
}

function select(path: string) {
  if (!mounted || props.disabled || stage.value !== "picker" || !matches.value.includes(path)) return;
  close(false);
  return props.split(path, props.path, props.paths);
}

function escape(event: KeyboardEvent) {
  if (stage.value === "closed" || event.isComposing) return;
  event.preventDefault();
  close();
}

function leave(event: FocusEvent) {
  const actions = event.currentTarget as HTMLElement;
  if (event.relatedTarget && !actions.contains(event.relatedTarget as Node)) close(false);
}
</script>

<template>
  <div class="note-actions" @keydown.esc="escape" @focusout="leave">
    <button ref="trigger" class="control" type="button" :aria-label="'Actions for ' + path"
      :disabled="disabled" :aria-expanded="stage !== 'closed'" @click="toggle">…</button>
    <div v-if="stage !== 'closed'" class="note-actions-panel">
      <button v-if="stage === 'actions'" ref="splitButton" class="control" type="button" @click="showPicker">Split</button>
      <template v-else>
        <label for="split-note-filter">Find a note to open beside</label>
        <input id="split-note-filter" ref="input" :value="query" type="search" autocomplete="off"
          @input="query = ($event.target as HTMLInputElement).value" />
        <button class="control" type="button" @click="close()">Cancel</button>
        <ul v-if="matches.length" class="split-note-results" aria-label="Listed notes">
          <li v-for="target in matches.slice(0, limit)" :key="target">
            <button class="control path-label" type="button" :aria-label="'Split with ' + target"
              @click="select(target)"><bdi>{{ target }}</bdi></button>
          </li>
        </ul>
        <p v-if="!matches.length" role="status">No matching notes.</p>
        <p v-else-if="matches.length > limit" role="status">Showing the first 50 notes. Refine your search for more.</p>
      </template>
    </div>
  </div>
</template>
