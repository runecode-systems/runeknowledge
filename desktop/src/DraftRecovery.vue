<script setup lang="ts">
defineProps<{ busy: boolean; canRecover: boolean }>();
defineEmits<{ recover: []; discard: [] }>();
</script>

<template>
  <section aria-label="Local draft recovery">
    <p>An unsaved Markdown draft is available on this device.</p>
    <div class="modes">
      <button class="control" type="button" :disabled="busy || !canRecover" @click="$emit('recover')">Recover draft</button>
      <button class="control" type="button" :disabled="busy" @click="$emit('discard')">Discard saved draft</button>
    </div>
  </section>
</template>
