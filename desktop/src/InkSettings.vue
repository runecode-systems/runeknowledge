<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { HEIGHT, WIDTH } from "./sketch-ink";
import { useSketchPen } from "./useSketchPen";
import { actions, buttonSlots, defaults, detectPenButtons, type ButtonSlot, type Gesture, type InkAction, type SideEvent } from "./pen-buttons";
import {
  clearPenPreferences, inkSettingsOpen, penBindings, savePenPreferences, verifiedPen, verifyPen,
} from "./ink-button-preferences";

const props = defineProps<{ disabled: boolean }>();
const dialog = ref<HTMLDialogElement | null>(null);
const opener = ref<HTMLButtonElement | null>(null);
const surface = ref<SVGSVGElement | null>(null);
const showing = ref(false);
const detecting = ref(false);
const step = ref(0);
const observation = ref("");
const observations = ref<string[]>([]);
const error = ref("");
let detection = detectPenButtons();

async function open() {
  showing.value = true;
  inkSettingsOpen.value = true;
  await nextTick();
  if (props.disabled) closed();
  else dialog.value?.showModal();
}

function closed() {
  showing.value = false;
  detecting.value = false;
  inkSettingsOpen.value = false;
  if (!props.disabled) opener.value?.focus();
}

function start() {
  verifiedPen.value = undefined;
  detection = detectPenButtons();
  step.value = 0;
  observation.value = "";
  observations.value = [];
  error.value = "";
  detecting.value = true;
}

function receive(event: SideEvent) {
  if (event.phase === "cancel" || event.phase === "unavailable") {
    detection.cancel();
    return;
  }
  if (event.phase !== "down" && event.phase !== "up") return;
  observation.value = `${event.name} · GTK button ${event.button} · ${event.contact ? "contact" : "hover"} · ${event.phase === "down" ? "press" : "release"}`;
  const result = detection.receive(event);
  if (typeof result === "number" || typeof result === "object") {
    observations.value.push(`Button ${step.value < 2 ? 1 : 2}: ${event.name} · GTK ${event.button} · ${event.contact ? "contact" : "hover"} · press and release`);
    observation.value = "";
  }
  if (typeof result === "number") {
    step.value = result;
    error.value = "";
  } else if (typeof result === "object") {
    detecting.value = false;
    saved(verifyPen(result));
  } else if (result) {
    error.value = {
      source: "Use the same pen for all four checks.",
      contact: "Hover and contact reported different buttons. Try the same physical button again.",
      duplicate: "Both physical buttons reported the same GTK button. Separate bindings are unavailable.",
    }[result];
  }
}

const nativePen = useSketchPen(surface, () => dialog.value,
  () => inkSettingsOpen.value && detecting.value && !props.disabled,
  event => { if (event.phase === "cancel") detection.cancel(); },
  () => detection.cancel(),
  () => { error.value = "GTK pen input is unavailable here."; },
  { mode: () => ({ mode: "detect" }), receive, reset: () => { observation.value = ""; } });

function saved(success: boolean) {
  error.value = success ? "" : "Changes could not be saved on this computer.";
}

function clearDetection() {
  detecting.value = false;
  observation.value = "";
  observations.value = [];
  saved(clearPenPreferences());
}

function restoreDefaults() {
  penBindings.value = defaults();
  saved(savePenPreferences());
}

function setBinding(slot: ButtonSlot, gesture: Gesture, event: Event) {
  penBindings.value[slot][gesture] = (event.target as HTMLSelectElement).value as InkAction;
  saved(savePenPreferences());
}

const gestures = ["tap", "hold"] as const;
const options = Object.keys(actions) as InkAction[];

watch(() => props.disabled, disabled => {
  if (disabled && dialog.value?.open) dialog.value.close();
});
onBeforeUnmount(() => {
  if (showing.value) closed();
});
</script>

<template>
  <button ref="opener" type="button" class="control" :disabled="disabled" @click="open">Settings</button>
  <dialog v-if="showing" ref="dialog" class="ink-settings" aria-label="RuneKnowledge Settings" @close="closed">
    <h2>RuneKnowledge Settings</h2>
    <h3>Ink</h3>
    <p v-if="!nativePen" role="status">Pen button detection is available on the GTK desktop.</p>
    <template v-else>
      <p v-if="verifiedPen" role="status">{{ verifiedPen.name }} · Button 1 reports GTK {{ verifiedPen.buttons[0] }} ·
        Button 2 reports GTK {{ verifiedPen.buttons[1] }}</p>
      <p v-else role="status">Pen button bindings are unavailable until both buttons are detected this session.</p>
      <button v-if="!detecting" class="control" type="button" @click="start">Detect buttons</button>
      <template v-else>
        <p role="status">Button {{ step < 2 ? 1 : 2 }}. {{ step % 2 === 0
          ? "Hover the pen over the test area and press and release the side button."
          : "Touch the tip to the test area and press and release the same side button before lifting." }}</p>
        <p>Use the other physical button when prompted for Button 2. Keep the pen in the test area.</p>
        <svg ref="surface" class="sketch-surface ink-detection-surface" :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
          role="img" aria-label="Pen button test area" @contextmenu.prevent>
          <rect class="sketch-paper" :width="WIDTH" :height="HEIGHT" />
        </svg>
        <button class="control" type="button" @click="detecting = false">Stop detection</button>
      </template>
      <p v-if="observation" role="status">{{ observation }}</p>
      <ul v-if="observations.length" aria-label="Observed pen buttons">
        <li v-for="line in observations" :key="line">{{ line }}</li>
      </ul>
      <fieldset v-for="slot in buttonSlots" :key="slot" :disabled="!verifiedPen">
        <legend>Button {{ slot + 1 }}</legend>
        <label v-for="gesture in gestures" :key="gesture">{{ gesture === "tap" ? "Tap" : "Hold" }}
          <select :value="penBindings[slot][gesture]" @change="setBinding(slot, gesture, $event)">
            <option v-for="action in options.filter(action => gesture === 'hold' || action !== 'temporary-erase')"
              :key="action" :value="action">
              {{ actions[action] }}
            </option>
          </select>
        </label>
      </fieldset>
      <button class="control" type="button" :disabled="!verifiedPen" @click="restoreDefaults">Restore default bindings</button>
      <button class="control" type="button" @click="clearDetection">Clear pen and bindings</button>
      <p v-if="error" role="alert">{{ error }}</p>
    </template>
    <form method="dialog"><button class="control" type="submit" autofocus>Close Settings</button></form>
  </dialog>
</template>
