<script setup lang="ts">
import { ref } from "vue";
import NoteReader from "./NoteReader.vue";

defineProps<{
  id: string;
  draft: { result?: string };
  draftText: string;
  source: string | null;
  external: { content: string } | null;
  saving: boolean;
  recovering: boolean;
  composing: boolean;
  dirty: boolean;
  save: () => Promise<void>;
  recover: () => Promise<void>;
  discard: () => void;
}>();
defineEmits<{
  input: [event: Event];
  compositionstart: [];
  compositionend: [event: CompositionEvent];
}>();
const field = ref<HTMLTextAreaElement | null>(null);
defineExpose({ field });
</script>

<template>
  <div class="source-editor">
    <div class="modes">
      <button class="primary" :class="{ 'is-pending': saving }" type="button"
        :disabled="saving || recovering || composing || !!draft.result"
        @click="save" aria-keyshortcuts="Meta+S Control+S">Save</button>
      <button v-if="draft.result && draft.result !== 'invalidated'" class="control"
        :class="{ 'is-pending': recovering }" type="button"
        :disabled="recovering || composing" @click="recover">Reread original note</button>
      <button class="control" type="button" :disabled="saving || recovering || composing" @click="discard">
        {{ draft.result || dirty || composing ? 'Discard changes' : 'Cancel' }}
      </button>
    </div>
    <div class="edit-split">
      <div class="edit-source">
        <label :for="id">Markdown source</label>
        <textarea :id="id" ref="field" :value="draftText"
          :readonly="saving || recovering" spellcheck="false" autocapitalize="off" autocomplete="off"
          @input="$emit('input', $event)" @compositionstart="$emit('compositionstart')"
          @compositionend="$emit('compositionend', $event)" />
      </div>
      <section class="side-preview" aria-label="Live preview">
        <h3>Live preview</h3>
        <NoteReader :content="source ?? draftText" mode="read" />
      </section>
    </div>
    <div v-if="external">
      <h3>Current on-disk source</h3>
      <NoteReader :content="external.content" mode="source" />
    </div>
  </div>
</template>
