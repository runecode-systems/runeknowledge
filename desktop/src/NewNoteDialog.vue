<script setup lang="ts">
import { nextTick, onMounted, onUnmounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { Note } from "./notebook";

const props = defineProps<{ session: string; folder: string; nextOrder: () => number }>();
const emit = defineEmits<{ close: [uncertain: boolean]; created: [Note & { paths: string[] }] }>();
const dialog = ref<HTMLDialogElement | null>(null);
const field = ref<HTMLInputElement | null>(null);
const cancelButton = ref<HTMLButtonElement | null>(null);
const prepared = ref<{ token: string; destination: string } | null>(null);
const destination = ref("");
const name = ref("");
const phase = ref<"preparing" | "ready" | "creating" | "closing">("preparing");
const uncertain = ref(false);
let finished = false;
onUnmounted(() => { finished = true; });

async function bounded<T>(request: Promise<T>): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([request, new Promise<never>((_, reject) => {
      timer = setTimeout(() => reject("acknowledgement_timeout"), 10_000);
    })]);
  } finally {
    clearTimeout(timer);
  }
}

function cancelIntent(session: string, token: string) {
  // This token is never reused. A future prepare replaces an unused intent.
  void invoke("cancel_new_note", { session, token }).catch(() => {});
}
const error = ref("");

function describe(reason: unknown) {
  switch (reason) {
    case "invalid_name": return "Use a name up to 252 UTF-8 bytes before the optional lowercase .md. Spaces and periods are allowed inside the name. Avoid leading or trailing whitespace, a final period, a repeated extension, reserved names such as CON, and characters like < > : \" / \\ | ? *.";
    case "picker_busy": return "The Notebook is busy. Try Create again.";
    case "folder_busy": return "The Notebook is busy. Close this form and try New Note again.";
    case "name_exists": return "That name or an equivalent spelling already exists in this folder.";
    case "folder_changed":
    case "notebook_changed":
    case "inactive_session": return "The destination or Notebook contents changed. Reopen the Notebook to refresh it.";
    case "incomplete_scope": return "Creating a note requires a complete Notebook inspection.";
    case "creation_uncertain": return "Creation could not be confirmed. Check the destination before trying again.";
    default: return "Could not create a note in this folder.";
  }
}

onMounted(async () => {
  dialog.value?.showModal();
  cancelButton.value?.focus();
  const session = props.session;
  const request = invoke<{ token: string; destination: string }>("prepare_new_note", {
    session, folder: props.folder,
  });
  try {
    const intent = await bounded(request);
    if (finished) {
      void cancelIntent(session, intent.token);
      return;
    }
    prepared.value = intent;
    destination.value = intent.destination;
  } catch (reason) {
    if (reason === "acknowledgement_timeout") {
      void request.then(intent => cancelIntent(session, intent.token), () => {});
      if (!finished) error.value = "Could not confirm the destination. Close this form and try again.";
    } else if (!finished) {
      uncertain.value = reason === "creation_uncertain";
      error.value = describe(reason);
    }
  }
  if (finished) return;
  phase.value = "ready";
  await nextTick();
  if (prepared.value) field.value?.focus();
});

function cancel() {
  if (finished) return;
  const creating = phase.value === "creating";
  finished = true;
  phase.value = "closing";
  if (prepared.value) cancelIntent(props.session, prepared.value.token);
  dialog.value?.close();
  emit("close", creating || uncertain.value);
}

async function create() {
  const intent = prepared.value;
  if (finished || phase.value !== "ready" || !intent || !name.value) return;
  phase.value = "creating";
  error.value = "";
  try {
    const reply = await bounded(invoke<Note & { paths: string[] }>("create_new_note", {
      session: props.session, token: intent.token, name: name.value, order: props.nextOrder(),
    }));
    if (finished) return;
    if (reply.session !== props.session || !reply.paths.includes(reply.path)) throw "creation_uncertain";
    finished = true;
    dialog.value?.close();
    emit("created", reply);
    return;
  } catch (reason) {
    if (finished) return;
    // Only explicit native prepublication outcomes establish that nothing was created.
    uncertain.value = !["invalid_name", "picker_busy", "folder_busy", "name_exists",
      "folder_changed", "notebook_changed", "inactive_session", "incomplete_scope",
      "cannot_create", "expired_intent"].some(code => reason === code);
    error.value = describe(uncertain.value ? "creation_uncertain" : reason);
    if (reason !== "invalid_name" && reason !== "picker_busy") {
      prepared.value = null;
      if (uncertain.value) cancelIntent(props.session, intent.token);
    }
  }
  phase.value = "ready";
  await nextTick();
  if (prepared.value) field.value?.focus();
  else cancelButton.value?.focus();
}
</script>

<template>
  <dialog ref="dialog" class="new-note-dialog" aria-labelledby="new-note-title" @cancel.prevent="cancel">
    <h2 id="new-note-title">New Note</h2>
    <p v-if="destination">Destination <bdi class="new-note-path">{{ destination }}</bdi></p>
    <p v-else-if="phase === 'preparing'" role="status">Checking destination…</p>
    <form @submit.prevent="create">
      <label for="new-note-name">Note name</label>
      <input id="new-note-name" ref="field" :value="name" @input="name = ($event.target as HTMLInputElement).value"
        :disabled="!prepared || phase !== 'ready'" aria-describedby="new-note-name-help"
        autocomplete="off" required maxlength="255" />
      <p id="new-note-name-help" class="muted">The note will be saved as a .md file.</p>
      <p v-if="error" role="alert">{{ error }}</p>
      <div class="new-note-actions">
        <button type="button" class="control" ref="cancelButton" :aria-disabled="phase === 'closing'" @click="cancel">Cancel</button>
        <button type="submit" class="primary" :disabled="!prepared || phase !== 'ready' || !name">Create</button>
      </div>
    </form>
  </dialog>
</template>
