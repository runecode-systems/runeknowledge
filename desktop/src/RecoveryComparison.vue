<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";

const props = defineProps<{
  id: string; current: string | null; retained: string; label: string; original?: string;
}>();
const message = ref("");
const comparison = ref<HTMLElement>();
const versions = computed(() => {
  // Rebuild the version identities when any part of the comparison changes.
  const { id, current, retained, label, original } = props;
  return { id, original, entries: [
    { key: "current", label: "Current on-disk Markdown", source: current },
    { key: "retained", label, source: retained },
  ] };
});
let alive = true;
let generation = 0;
function clearCopy() {
  generation++;
  message.value = "";
}
watch(versions, clearCopy, { flush: "sync" });
onBeforeUnmount(() => {
  alive = false;
  clearCopy();
});

async function copy(version: (typeof versions.value.entries)[number], event: Event) {
  const button = event.currentTarget as HTMLButtonElement | null;
  if (!alive || !button?.isConnected || !comparison.value?.contains(button)
    || !versions.value.entries.includes(version) || version.source === null) return;
  const request = ++generation;
  try {
    await navigator.clipboard.writeText(version.source);
    if (request === generation) message.value = "Copied Markdown.";
  } catch {
    if (request !== generation) return;
    message.value = "Clipboard unavailable. Select the source and use your keyboard’s Copy command.";
    if (button.isConnected && button.ownerDocument.activeElement === button) {
      const field = button.previousElementSibling?.querySelector("pre");
      field?.focus();
      const selection = button.ownerDocument.getSelection?.();
      if (field && selection) {
        const range = button.ownerDocument.createRange();
        range.selectNodeContents(field);
        selection.removeAllRanges();
        selection.addRange(range);
      }
    }
  }
}
</script>

<template>
  <section ref="comparison" class="recovery-comparison" aria-label="Markdown comparison">
    <div class="recovery-versions">
      <div v-for="version in versions.entries" :key="version.key">
        <h3 :id="id + '-' + version.key">{{ version.label }}</h3>
        <p v-if="version.source === null">Current source could not be verified.</p>
        <template v-else>
          <div class="recovery-source">
            <pre tabindex="0" :aria-labelledby="id + '-' + version.key">{{ version.source }}</pre>
          </div>
          <button class="control" type="button" @click="copy(version, $event)">Copy {{ version.label }}</button>
        </template>
      </div>
    </div>
    <details v-if="original !== undefined">
      <summary>Original editing base</summary>
      <pre class="recovery-source" tabindex="0" aria-label="Original editing base">{{ original }}</pre>
    </details>
    <p role="status" v-if="message">{{ message }}</p>
  </section>
</template>

<style scoped>
.recovery-versions {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 17rem), 1fr));
  gap: 1rem;
}
.recovery-versions > div { min-width: 0; }
.recovery-source { max-height: 18rem; overflow: auto; }
pre { white-space: pre-wrap; overflow-wrap: anywhere; }
pre:focus-visible, summary:focus-visible { outline: 2px solid currentColor; outline-offset: 2px; }
</style>
