<script setup lang="ts">
import { computed } from "vue";

const props = defineProps<{ path: string; notebookLabel: string }>();
const parts = computed(() => props.path.split("/"));
</script>

<template>
  <ol class="breadcrumbs" aria-label="Containing folders" role="list">
    <li class="path-label"><bdi>{{ notebookLabel }}</bdi></li>
    <li v-for="(part, index) in parts.slice(0, -1)" :key="index" class="path-label">
      <span aria-hidden="true">/</span> <bdi>{{ part }}</bdi>
    </li>
  </ol>
  <div class="note-heading">
    <h2 class="note-title path-label"><bdi>{{ parts.at(-1) }}</bdi></h2>
    <slot />
  </div>
</template>
