<script setup lang="ts">
import { computed } from "vue";
import InkIcon from "./InkIcon.vue";
import InkImage from "./InkImage.vue";
import MarkedText from "./MarkedText";
import type { Stroke } from "./sketch-ink";
import { inkReferences, type InkReference, type SketchTarget } from "./sketch-reference";

const props = defineProps<{
  text: string; phrase?: string; target?: SketchTarget; showInk?: boolean;
  localInk?: ReadonlyMap<string, readonly Stroke[]>;
  references?: readonly InkReference[];
}>();
const emit = defineEmits<{ ink: [reference: InkReference, event: MouseEvent] }>();
const parts = computed(() => {
  let end = 0;
  const tokens = (props.references ?? inkReferences(props.text)).map(reference => {
    const before = props.text.slice(end, reference.from);
    end = reference.to;
    return { before, reference };
  });
  return { tokens, tail: props.text.slice(end) };
});
</script>

<template>
  <template v-for="{ before, reference } in parts.tokens" :key="reference.from">
    <MarkedText :text="before" :phrase="phrase" /><mark v-if="reference.anchor" class="ink-attachment"
      :aria-label="`Text with ink: ${reference.anchor}`"><MarkedText :text="reference.anchor" :phrase="phrase" /></mark><button type="button" class="ink-reference"
      :data-ink-end="reference.to" :aria-label="`Open ink: ${reference.title}`" @click="emit('ink', reference, $event)">
      <InkIcon /><span dir="auto">{{ reference.title }}</span>
    </button><InkImage v-if="showInk" :title="reference.title" :asset="reference.asset"
      :target="target" :local="localInk?.get(reference.asset)" />
  </template><MarkedText :text="parts.tail" :phrase="phrase" />
</template>
