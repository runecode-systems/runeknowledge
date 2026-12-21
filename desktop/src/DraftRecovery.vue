<script setup lang="ts">
defineProps<{ busy: boolean; canRecover: boolean; matchesBase: boolean }>();
defineEmits<{ recover: []; discard: [] }>();
</script>

<template>
  <section aria-label="Local draft recovery">
    <p v-if="matchesBase">An unsaved Markdown draft is available on this device.</p>
    <p v-else>The note changed on disk. Review both versions.</p>
    <div class="modes">
      <button class="control" type="button" :disabled="busy || !canRecover" @click="$emit('recover')">
        {{ matchesBase ? 'Recover draft' : 'Review both versions' }}
      </button>
      <button class="control" type="button" :disabled="busy" @click="$emit('discard')">Discard saved draft</button>
    </div>
  </section>
</template>
