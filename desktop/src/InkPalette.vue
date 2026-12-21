<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { currentPaint, hexColor, movePin, preferences, replacePin, updateStyle } from "./ink-preferences";
import { INK_COLOR, opacityOf, pathOf, type InkMode, type PaintedStroke } from "./sketch-ink";

const props = defineProps<{ open: boolean; mode: InkMode }>();
const emit = defineEmits<{ toggle: [] }>();
const chip = ref<HTMLElement | null>(null);
const slot = ref(0);
const paint = computed(currentPaint);
const color = computed(() => paint.value[0]);
const draft = ref<string>();
const hex = computed(() => draft.value ?? color.value);
const normalizedHex = computed(() => "#" + hex.value.trim().toLowerCase().replace(/^#/, ""));
const channels = ["Red", "Green", "Blue"] as const;
const rgb = computed(() => channels.map((_, index) => parseInt(color.value.slice(1 + 2 * index, 3 + 2 * index), 16)));
const sample = computed<PaintedStroke>(() => {
  const width = paint.value[1];
  const end = preferences.value.tool === "Fountain" && props.mode === "pen" ? Math.round(width / 2) : width;
  return [...paint.value, [[[260, 310, end], [580, 240, width], [940, 280, width], [1340, 210, end]]]];
});
watch([() => props.open, () => preferences.value.tool], () => { draft.value = undefined; });

function chooseColor(value: string) {
  draft.value = undefined;
  updateStyle({ color: value });
}

function applyHex(event: Event) {
  draft.value = (event.target as HTMLInputElement).value;
  if (hexColor(normalizedHex.value)) updateStyle({ color: normalizedHex.value });
}

function applyChannel(index: number, event: Event) {
  const values = [...rgb.value];
  values[index] = Number((event.target as HTMLInputElement).value);
  chooseColor("#" + values.map(value => value.toString(16).padStart(2, "0")).join(""));
}

function move(offset: -1 | 1) {
  movePin(slot.value, offset);
  slot.value += offset;
}

function focusColor() {
  chip.value?.focus();
}

defineExpose({ focusColor });
</script>

<template>
  <div class="sketch-tool-group" role="group" aria-label="Ink colors">
    <details class="ink-palette" :open="open">
      <summary ref="chip" class="control" aria-keyshortcuts="P" :aria-label="`Choose ink color, ${color}`" @click.prevent="emit('toggle')">
        <span class="ink-color-dot" :style="{ backgroundColor: color }" aria-hidden="true"></span>
        Color
      </summary>
      <div v-if="open" class="ink-palette-panel">
        <div class="ink-color-fields" role="group" aria-label="Custom ink color">
          <label class="sketch-input">Hex
            <input class="ink-hex" type="text" spellcheck="false" :value="hex"
              :aria-invalid="!hexColor(normalizedHex)" @input="applyHex" @blur="draft = undefined" />
          </label>
          <label v-for="(channel, index) in channels" :key="channel" class="ink-color-channel">
            {{ channel }}
            <input type="range" min="0" max="255" :value="rgb[index]" @input="applyChannel(index, $event)" />
          </label>
        </div>
        <div class="ink-stroke-sample">
          <svg viewBox="0 0 160 52" aria-hidden="true">
            <path :d="pathOf(sample)" :fill="color" :opacity="opacityOf(sample)" />
            <path v-if="preferences.tool === 'Highlighter'" class="ink-sample-mark"
              :stroke="INK_COLOR" d="M36 29h23m5 0h25m5 0h30" />
          </svg>
          <span>{{ preferences.tool }} · {{ color }} · {{ paint[1] / 10 }} px</span>
        </div>
        <div v-if="preferences.recents.length" class="sketch-tool-group" role="group" aria-label="Recent ink colors">
          <span>Recent</span>
          <button v-for="recent in preferences.recents" :key="recent" type="button" class="control ink-swatch"
            :aria-label="`Recent color ${recent}`" :title="recent" :aria-pressed="color === recent"
            @click="chooseColor(recent)">
            <span class="ink-color-dot" :style="{ backgroundColor: recent }" aria-hidden="true"></span>
          </button>
        </div>
        <details class="ink-pin-editor">
          <summary>Edit pins</summary>
          <div class="sketch-tool-group">
            <label class="sketch-input">Pin
              <select :value="slot" @change="slot = Number(($event.target as HTMLSelectElement).value)">
                <option v-for="(pin, index) in preferences.pins" :key="index" :value="index">
                  {{ index + 1 }} · {{ pin }}
                </option>
              </select>
            </label>
            <button type="button" class="control" @click="replacePin(slot, color)">Replace with current</button>
            <button type="button" class="control" aria-label="Move pin left" :disabled="slot === 0" @click="move(-1)">←</button>
            <button type="button" class="control" aria-label="Move pin right" :disabled="slot === preferences.pins.length - 1" @click="move(1)">→</button>
          </div>
        </details>
      </div>
    </details>
    <button v-for="(pin, index) in preferences.pins" :key="index" type="button" class="control ink-swatch"
      :aria-label="`Pinned color ${index + 1}, ${pin}`" :title="pin" :aria-pressed="color === pin"
      @click="chooseColor(pin)">
      <span class="ink-color-dot" :style="{ backgroundColor: pin }" aria-hidden="true"></span>
    </button>
  </div>
</template>
