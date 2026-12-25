<script setup lang="ts">
import { computed, onBeforeUnmount, ref, shallowRef, watch } from "vue";
import RecoveryComparison from "./RecoveryComparison.vue";
import { publicationPaused, readRecoveryVersion, type Note } from "./notebook";

const props = defineProps<{ id: string; note: Note; blocked: boolean }>();
const emit = defineEmits<{ refresh: []; invalidate: [note: Note] }>();
const result = shallowRef<Awaited<ReturnType<typeof readRecoveryVersion>>>();
const pending = ref(false);
const error = ref("");
const operations = computed(() => props.note.recovery?.operations ?? []);
const labels = {
  prepared: "Pending recovery copy",
  exchanged: "Previous on-disk Markdown",
  superseded: "Earlier verified Markdown",
  ambiguous: "Unverified recovery operation",
};
let generation = 0;
let alive = true;
function retire() {
  generation++;
  result.value = undefined;
  pending.value = false;
  error.value = "";
}
watch(() => props.note, retire, { flush: "sync" });
watch(() => props.blocked, blocked => { if (blocked) retire(); }, { flush: "sync" });
onBeforeUnmount(() => {
  alive = false;
  retire();
});

async function compare(operation: number) {
  const note = props.note;
  const revision = note.recovery?.revision;
  if (!alive || props.blocked || pending.value || !revision) return;
  retire();
  const request = generation;
  pending.value = true;
  try {
    const reply = await readRecoveryVersion(note, revision, operation);
    if (request !== generation || note !== props.note) return;
    if (reply.session !== note.session || reply.path !== note.path || reply.revision !== revision
      || reply.operation !== operation || reply.evidence === "ambiguous") throw new Error("Unexpected recovery identity");
    result.value = reply;
  } catch (failure) {
    if (request !== generation || note !== props.note || props.blocked) return;
    if (failure === "notebook_changed" || failure === "inactive_session") emit("invalidate", note);
    else error.value = "Could not verify both versions. Refresh recovery and try again.";
  } finally {
    if (request === generation) pending.value = false;
  }
}
</script>

<template>
  <section v-if="operations.length || publicationPaused(note)" aria-label="Publication recovery">
    <p v-if="note.recovery?.status === 'paused'">This note has unresolved publication evidence.</p>
    <p v-else-if="publicationPaused(note)">Publication safety could not be verified.</p>
    <ul v-if="operations.length">
      <li v-for="operation in operations" :key="operation.id">
        <span v-if="operation.evidence === 'ambiguous'">Unverified recovery operation</span>
        <button v-else class="control" type="button" :disabled="blocked" :aria-disabled="pending || undefined"
          @click="compare(operation.id)">Review {{ labels[operation.evidence] }}</button>
      </li>
    </ul>
    <button class="control" type="button" :disabled="blocked" @click="retire(); $emit('refresh')">Refresh recovery</button>
    <p v-if="pending" role="status">Verifying versions…</p>
    <p v-if="error" role="status">{{ error }}</p>
    <RecoveryComparison v-if="result" :key="result.operation" :id="id" :current="result.current"
      :retained="result.retained" :label="labels[result.evidence]" />
  </section>
</template>
