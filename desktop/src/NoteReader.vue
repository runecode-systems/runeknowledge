<script setup lang="ts">
import { computed, nextTick, ref, shallowRef, watch } from "vue";
import { previewMarkdown } from "./reader";
import MarkedText from "./MarkedText";
import FloatingPanel from "./FloatingPanel.vue";
import InkText from "./InkText.vue";
import InkImage from "./InkImage.vue";
import type { Stroke } from "./sketch-ink";
import { inkReferences, type InkReference, type SketchTarget } from "./sketch-reference";

const props = withDefaults(defineProps<{
  content: string; mode: "read" | "source"; line?: number; phrase?: string;
  inkId?: string; inkHost?: HTMLElement | null; inkTarget?: SketchTarget;
  showInk?: boolean; localInk?: ReadonlyMap<string, readonly Stroke[]>;
}>(), { showInk: undefined });
const allInk = ref(false);
const expandInline = computed(() => props.showInk ?? allInk.value);
const references = computed(() => inkReferences(props.content));
const hasInk = computed(() => references.value.length > 0);
const ink = shallowRef<{ reference: InkReference; trigger: HTMLElement; anchor?: DOMRect }>();
const inkPanel = shallowRef<HTMLElement | null>(null);
function setInkPanel(element: HTMLElement | null) { inkPanel.value = element; }
async function openInk(reference: InkReference, event: MouseEvent) {
  if (!props.inkId) return;
  const trigger = event.currentTarget as HTMLElement;
  const opened = { reference, trigger, anchor: trigger.getBoundingClientRect?.() };
  ink.value = opened;
  await nextTick();
  if (ink.value === opened) inkPanel.value?.focus({ preventScroll: true });
}
function closeInk(restore = true) {
  if (restore && ink.value?.trigger.isConnected && inkPanel.value?.contains(inkPanel.value.ownerDocument.activeElement)) {
    ink.value.trigger.focus({ preventScroll: true });
  }
  ink.value = undefined;
}
function inkKey(event: KeyboardEvent) {
  if (event.key !== "Escape" || event.isComposing) return;
  event.preventDefault();
  closeInk();
}
watch(() => [props.mode, props.inkTarget?.session, props.inkTarget?.path, props.inkTarget?.revision], () => {
  closeInk(false);
  allInk.value = false;
});
watch(() => props.content, () => closeInk(false));
const preview = computed(() => previewMarkdown(props.content, props.inkId ? () => references.value : undefined));
const target = computed(() => {
  if (!props.line) return null;
  const { content, line } = props;
  let start = 0;
  for (let number = 1; number < line; number++) {
    const newline = content.indexOf("\n", start);
    if (newline === -1) return null;
    start = newline + 1;
  }
  if (start === content.length) return null;
  const newline = content.indexOf("\n", start);
  const end = newline < 0 ? content.length
    : newline > start && content[newline - 1] === "\r" ? newline - 1 : newline;
  return { before: content.slice(0, start), line: content.slice(start, end), after: content.slice(end) };
});
</script>

<template>
  <pre v-if="mode === 'source' && target" class="literal" aria-label="Markdown source">{{ target.before }}<span
    data-source-line tabindex="-1" :aria-label="`Line ${line}: ${target.line}`"><MarkedText :text="target.line"
      :phrase="phrase" /></span>{{ target.after }}</pre>
  <pre v-else-if="mode === 'source'" class="literal" aria-label="Markdown source">{{ content }}</pre>
  <article v-else-if="preview.kind === 'blocks'" class="prose" aria-label="Markdown preview" dir="auto">
    <label v-if="inkId && showInk === undefined && hasInk" class="ink-toggle">
      <input type="checkbox" :checked="allInk" @change="allInk = ($event.target as HTMLInputElement).checked" /> Show all ink
    </label>
    <template v-for="(block, index) in preview.blocks" :key="index">
      <div v-if="block.kind === 'heading'" class="markdown-heading" role="heading"
        :aria-level="Math.min(2 + block.level, 6)"><InkText v-if="inkId" :text="block.text" :references="block.references ?? []"
          :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" /><MarkedText v-else :text="block.text" :phrase="phrase" /></div>
      <blockquote v-else-if="block.kind === 'quote'"><InkText v-if="inkId" :text="block.text" :references="block.references ?? []"
          :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" /><MarkedText v-else :text="block.text" :phrase="phrase" /></blockquote>
      <pre v-else-if="block.kind === 'code'"><code><MarkedText :text="block.text" :phrase="phrase" /></code></pre>
      <ol v-else-if="block.kind === 'ordered'" :start="block.start">
        <li v-for="(item, itemIndex) in block.items" :key="itemIndex"><InkText v-if="inkId" :text="item" :references="block.itemReferences?.[itemIndex] ?? []"
          :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" /><MarkedText v-else :text="item" :phrase="phrase" /></li>
      </ol>
      <ul v-else-if="block.kind === 'unordered'">
        <li v-for="(item, itemIndex) in block.items" :key="itemIndex"><InkText v-if="inkId" :text="item" :references="block.itemReferences?.[itemIndex] ?? []"
          :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" /><MarkedText v-else :text="item" :phrase="phrase" /></li>
      </ul>
      <p v-else-if="block.kind === 'paragraph' && block.strong"><template v-for="(part, partIndex) in block.strong" :key="partIndex">
        <strong v-if="partIndex % 2"><InkText v-if="inkId" :text="part" :references="block.strongReferences?.[partIndex] ?? []"
          :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" /><MarkedText v-else :text="part" :phrase="phrase" /></strong>
        <InkText v-else-if="inkId" :text="part" :references="block.strongReferences?.[partIndex] ?? []"
          :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" /><MarkedText v-else :text="part" :phrase="phrase" />
      </template></p>
      <p v-else>
        <InkText v-if="inkId && block.kind === 'paragraph'" :text="block.text" :references="block.references ?? []"
          :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" />
        <MarkedText v-else :text="block.text" :phrase="phrase" />
      </p>
    </template>
  </article>
  <p v-else-if="preview.kind === 'empty'" class="muted">This note is empty.</p>
  <p v-else-if="preview.kind === 'limit'" class="muted">This note exceeds the preview limit. Choose Source to read its Markdown.</p>
  <template v-else>
    <p class="muted">Showing literal Markdown for this note.</p>
    <label v-if="inkId && showInk === undefined && hasInk" class="ink-toggle">
      <input type="checkbox" :checked="allInk" @change="allInk = ($event.target as HTMLInputElement).checked" /> Show all ink
    </label>
    <div v-if="inkId && hasInk" class="ink-author-source literal" aria-label="Literal Markdown preview">
      <InkText :text="content" :references="references" :phrase="phrase" :target="inkTarget" :local-ink="localInk" :show-ink="expandInline" @ink="openInk" />
    </div>
    <pre v-else class="literal" aria-label="Literal Markdown preview"><MarkedText :text="content" :phrase="phrase" /></pre>
  </template>
  <FloatingPanel v-if="ink && inkId" :id="inkId" :title="ink.reference.title" :host="inkHost"
    :set-element="setInkPanel" :anchor="ink.anchor" @close="closeInk()" @keydown="inkKey" @focusin.stop>
    <InkImage :key="ink.reference.asset" :asset="ink.reference.asset" :title="ink.reference.title"
      :target="inkTarget" :local="localInk?.get(ink.reference.asset)" />
  </FloatingPanel>
</template>
