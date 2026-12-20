<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { currentPaint, hexColor, movePin, preferences, replacePin, updateStyle } from "./ink-preferences";

const props = defineProps<{ open: boolean }>();
const emit = defineEmits<{ toggle: [] }>();
const chip = ref<HTMLElement | null>(null);
const slot = ref(0);
const color = computed(() => currentPaint()[0]);
const hex = ref(color.value);
watch(color, value => { hex.value = value; });

function applyHex(event: Event) {
  const input = event.target as HTMLInputElement;
  hex.value = input.value.trim().toLowerCase();
  if (hexColor(hex.value)) updateStyle({ color: hex.value });
}

function move(offset: -1 | 1) {
  movePin(slot.value, offset);
  slot.value += offset;
}

function close(event: KeyboardEvent) {
  if (!props.open) return;
  event.stopPropagation();
  event.preventDefault();
  emit("toggle");
  chip.value?.focus();
}
</script>

<template>
  <div class="sketch-tool-group" role="group" aria-label="Ink colors">
    <details class="ink-palette" :open="open" @keydown.esc="close">
      <summary ref="chip" class="control" aria-keyshortcuts="P" :aria-label="`Choose ink color, ${color}`" @click.prevent="emit('toggle')">
        <span class="ink-color-dot" :style="{ backgroundColor: color }" aria-hidden="true"></span>
        Color
      </summary>
      <div v-if="open" class="ink-palette-panel">
        <div class="sketch-tool-group">
          <label class="sketch-input">Color
            <input type="color" :value="color" @input="applyHex" />
          </label>
          <label class="sketch-input">Hex
            <input class="ink-hex" type="text" maxlength="7" spellcheck="false" :value="hex"
              :aria-invalid="!hexColor(hex)" @input="applyHex" @blur="hex = color" />
          </label>
        </div>
        <div v-if="preferences.recents.length" class="sketch-tool-group" role="group" aria-label="Recent ink colors">
          <span>Recent</span>
          <button v-for="recent in preferences.recents" :key="recent" type="button" class="control ink-swatch"
            :aria-label="`Recent color ${recent}`" :title="recent" :aria-pressed="color === recent"
            @click="updateStyle({ color: recent })">
            <span class="ink-color-dot" :style="{ backgroundColor: recent }" aria-hidden="true"></span>
          </button>
        </div>
        <div class="sketch-tool-group" role="group" aria-label="Manage pinned colors">
          <label class="sketch-input">Pin
            <select :value="slot" @change="slot = Number(($event.target as HTMLSelectElement).value)">
              <option v-for="(pin, index) in preferences.pins" :key="index" :value="index">
                {{ index + 1 }} · {{ pin }}
              </option>
            </select>
          </label>
          <button type="button" class="control" @click="replacePin(slot, color)">Replace with current</button>
          <button type="button" class="control" aria-label="Move pin left" :disabled="slot === 0" @click="move(-1)">←</button>
          <button type="button" class="control" aria-label="Move pin right" :disabled="slot === 5" @click="move(1)">→</button>
        </div>
      </div>
    </details>
    <button v-for="(pin, index) in preferences.pins" :key="index" type="button" class="control ink-swatch"
      :aria-label="`Pinned color ${index + 1}, ${pin}`" :title="pin" :aria-pressed="color === pin"
      @click="updateStyle({ color: pin })">
      <span class="ink-color-dot" :style="{ backgroundColor: pin }" aria-hidden="true"></span>
    </button>
  </div>
</template>
