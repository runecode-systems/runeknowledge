<script setup lang="ts">
import { computed } from "vue";
import { previewMarkdown } from "./reader";

const props = defineProps<{ content: string; mode: "read" | "source" }>();
const preview = computed(() => previewMarkdown(props.content));
</script>

<template>
  <pre v-if="mode === 'source'" class="literal" aria-label="Markdown source">{{ content }}</pre>
  <article v-else-if="preview.kind === 'blocks'" class="prose" aria-label="Markdown preview" dir="auto">
    <template v-for="(block, index) in preview.blocks" :key="index">
      <div v-if="block.kind === 'heading'" class="markdown-heading" role="heading"
        :aria-level="Math.min(2 + block.level, 6)">{{ block.text }}</div>
      <blockquote v-else-if="block.kind === 'quote'">{{ block.text }}</blockquote>
      <pre v-else-if="block.kind === 'code'"><code>{{ block.text }}</code></pre>
      <ol v-else-if="block.kind === 'ordered'" :start="block.start">
        <li v-for="(item, itemIndex) in block.items" :key="itemIndex">{{ item }}</li>
      </ol>
      <ul v-else-if="block.kind === 'unordered'">
        <li v-for="(item, itemIndex) in block.items" :key="itemIndex">{{ item }}</li>
      </ul>
      <p v-else>{{ block.text }}</p>
    </template>
  </article>
  <p v-else-if="preview.kind === 'empty'" class="muted">This note is empty.</p>
  <p v-else-if="preview.kind === 'limit'" class="muted">This note exceeds the preview limit. Choose Source to read its Markdown.</p>
  <template v-else>
    <p class="muted">Showing literal Markdown for this note.</p>
    <pre class="literal" aria-label="Literal Markdown preview">{{ content }}</pre>
  </template>
</template>
