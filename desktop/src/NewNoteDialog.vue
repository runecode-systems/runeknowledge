<script setup lang="ts">
import { nextTick, onMounted, ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import type { Note } from "./notebook";

const props = defineProps<{ session: string; folder: string; nextOrder: () => number }>();
const emit = defineEmits<{ close: []; created: [Note & { paths: string[] }] }>();
const dialog = ref<HTMLDialogElement | null>(null);
const field = ref<HTMLInputElement | null>(null);
const cancelButton = ref<HTMLButtonElement | null>(null);
const prepared = ref<{ token: string; destination: string } | null>(null);
const destination = ref("");
const name = ref("");
const pending = ref(true);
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
  try {
    const intent = await invoke<{ token: string; destination: string }>("prepare_new_note", {
      session: props.session, folder: props.folder,
    });
    prepared.value = intent;
    destination.value = intent.destination;
  } catch (reason) {
    error.value = describe(reason);
  } finally {
    pending.value = false;
  }
  await nextTick();
  if (prepared.value) field.value?.focus();
});

async function cancel() {
  if (pending.value) return;
  pending.value = true;
  try {
    if (prepared.value) {
      await invoke("cancel_new_note", { session: props.session, token: prepared.value.token });
    }
  } catch {
    // A future prepare replaces any intent whose cancellation could not be delivered.
  } finally {
    dialog.value?.close();
    emit("close");
  }
}

async function create() {
  const intent = prepared.value;
  if (pending.value || !intent || !name.value) return;
  pending.value = true;
  error.value = "";
  try {
    const reply = await invoke<Note & { paths: string[] }>("create_new_note", {
      session: props.session, token: intent.token, name: name.value, order: props.nextOrder(),
    });
    dialog.value?.close();
    emit("created", reply);
    return;
  } catch (reason) {
    error.value = describe(reason);
    if (reason !== "invalid_name" && reason !== "picker_busy") prepared.value = null;
  } finally {
    pending.value = false;
  }
  await nextTick();
  if (prepared.value) field.value?.focus();
  else cancelButton.value?.focus();
}
</script>

<template>
  <dialog ref="dialog" class="new-note-dialog" aria-labelledby="new-note-title" @cancel.prevent="cancel">
    <h2 id="new-note-title">New Note</h2>
    <p v-if="destination">Destination <bdi class="new-note-path">{{ destination }}</bdi></p>
    <p v-else-if="pending" role="status">Checking destination…</p>
    <form @submit.prevent="create">
      <label for="new-note-name">Note name</label>
      <input id="new-note-name" ref="field" :value="name" @input="name = ($event.target as HTMLInputElement).value"
        :disabled="!prepared || pending" aria-describedby="new-note-name-help"
        autocomplete="off" required maxlength="255" />
      <p id="new-note-name-help" class="muted">The note will be saved as a .md file.</p>
      <p v-if="error" role="alert">{{ error }}</p>
      <div class="new-note-actions">
        <button type="button" class="control" ref="cancelButton" :aria-disabled="pending" @click="cancel">Cancel</button>
        <button type="submit" class="primary" :disabled="!prepared || pending || !name">Create</button>
      </div>
    </form>
  </dialog>
</template>
