<script setup lang="ts">
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { HEIGHT, WIDTH } from "./sketch-ink";
import { useSketchPen } from "./useSketchPen";
import { actions, defaults, detectPenButtons, type Binding, type Gesture, type InkAction, type SideEvent } from "./pen-buttons";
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
const ready = ref(false);
const checkingSecond = ref(false);
const nativeEraser = ref(false);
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
  if (detecting.value) stop();
  inkSettingsOpen.value = false;
  if (!props.disabled) opener.value?.focus();
}

function start() {
  verifiedPen.value = undefined;
  detection = detectPenButtons();
  clearObservation();
  checkingSecond.value = false;
  error.value = "";
  detecting.value = true;
}

function cancelEdge() {
  detection.cancel();
  observation.value = "";
}

function receive(event: SideEvent) {
  if (event.phase === "ambiguous_contact") {
    stop();
    detection = detectPenButtons();
    error.value = "Pen tip contact could not be verified. Release the side button, lift the pen, then detect again.";
    return;
  }
  if (event.phase === "unavailable") {
    unavailable();
    return;
  }
  if (event.phase === "cancel") {
    cancelEdge();
    return;
  }
  if (event.phase !== "down" && event.phase !== "up") return;
  observation.value = `${event.name} · GTK button ${event.button} · ${event.contact ? "contact" : "hover"} · ${event.phase === "down" ? "press" : "release"}`;
  const deciding = (step.value === 2 && !checkingSecond.value) || step.value === 4;
  const result = detection.receive(event, !deciding);
  ready.value = detection.verified() !== undefined;
  if (deciding && ready.value) observation.value = "";
  if (typeof result === "number") {
    observations.value.push(`Button ${step.value < 2 ? 1 : 2}: ${event.name} · GTK ${event.button} · ${event.contact ? "contact" : "hover"} · press and release`);
    observation.value = "";
    step.value = result;
    error.value = "";
  } else if (result) {
    error.value = {
      source: "Use the same pen for every check.",
      contact: "Hover and contact reported different buttons. Try the same physical button again.",
      duplicate: "Both physical buttons reported the same GTK button. Separate bindings are unavailable.",
    }[result];
  }
}

function unavailable() {
  clearObservation();
  detecting.value = false;
  error.value = "GTK pen input is unavailable here.";
}

function saveDetection() {
  if (step.value !== 4 && (step.value !== 2 || checkingSecond.value)) return;
  const pen = detection.verified();
  if (!pen) return;
  detecting.value = false;
  saved(verifyPen(pen));
}

function checkAnotherSwitch() {
  if (!detection.verified()) return;
  checkingSecond.value = true;
}

const nativePen = useSketchPen(surface, () => dialog.value,
  () => inkSettingsOpen.value && detecting.value && !props.disabled,
  event => {
    if (event.phase === "down" && event.eraser) nativeEraser.value = true;
    if (event.phase === "cancel") cancelEdge();
  },
  cancelEdge,
  unavailable,
  { mode: () => ({ mode: "detect" }), receive, reset: () => { observation.value = ""; } });

function saved(success: boolean) {
  error.value = success ? "" : "Changes could not be saved on this computer.";
}

function clearObservation() {
  step.value = 0;
  ready.value = false;
  nativeEraser.value = false;
  observation.value = "";
  observations.value = [];
}

function stop() {
  detecting.value = false;
  clearObservation();
  error.value = "";
}

function clearDetection() {
  stop();
  saved(clearPenPreferences());
}

function restoreDefaults() {
  if (!verifiedPen.value) return;
  penBindings.value = defaults(verifiedPen.value.buttons.length);
  saved(savePenPreferences());
}

function setBinding(binding: Binding, gesture: Gesture, event: Event) {
  binding[gesture] = (event.target as HTMLSelectElement).value as InkAction;
  if (!binding.custom?.includes(gesture)) binding.custom = [...(binding.custom ?? []), gesture];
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
      <p v-if="verifiedPen" role="status">{{ verifiedPen.name }} · {{ verifiedPen.buttons.length === 1 ? "1 customizable button" : "2 customizable buttons" }}</p>
      <p v-else role="status">Verify a side button in hover and contact to enable bindings for this session.</p>
      <button v-if="!detecting" class="control" type="button" @click="start">Detect buttons</button>
      <template v-else>
        <p v-if="step === 2 && !checkingSecond" role="status">Button 1 is customizable. Save it or check a different physical switch.</p>
        <p v-else-if="step === 4" role="status">Both buttons are customizable.</p>
        <p v-else role="status">Button {{ step < 2 ? 1 : 2 }}. {{ step % 2 === 0
          ? "Hover the pen over the test area and press and release the side button."
          : "Touch the tip to the test area and press and release the same side button before lifting." }}</p>
        <p>Keep the pen in the test area during each check.</p>
        <svg ref="surface" class="sketch-surface ink-detection-surface" :viewBox="`0 0 ${WIDTH} ${HEIGHT}`"
          role="img" aria-label="Pen button test area" @contextmenu.prevent>
          <rect class="sketch-paper" :width="WIDTH" :height="HEIGHT" />
        </svg>
        <template v-if="step === 2 && !checkingSecond">
          <button class="control" type="button" :disabled="!ready" @click="saveDetection">Save one button</button>
          <button class="control" type="button" :disabled="!ready" @click="checkAnotherSwitch">Check another switch</button>
        </template>
        <button v-if="step === 4" class="control" type="button" :disabled="!ready" @click="saveDetection">Save two buttons</button>
        <button class="control" type="button" @click="stop">Stop detection</button>
      </template>
      <p v-if="observation" role="status">{{ observation }}</p>
      <ul v-if="observations.length" aria-label="Observed pen buttons">
        <li v-for="line in observations" :key="line">{{ line }}</li>
      </ul>
      <p v-if="nativeEraser" role="status">Native eraser observed in the test area.</p>
      <template v-if="verifiedPen">
        <p v-if="verifiedPen.buttons.length === 1">Second customizable button: Not detected.</p>
        <fieldset v-for="(binding, slot) in penBindings" :key="slot">
          <legend>Button {{ slot + 1 }} · GTK {{ verifiedPen.buttons[slot] }}</legend>
          <label v-for="gesture in gestures" :key="gesture">{{ gesture === "tap" ? "Tap" : "Hold" }}
            <select :value="binding[gesture]" @change="setBinding(binding, gesture, $event)">
              <option v-for="action in options.filter(action => gesture === 'hold' || action !== 'temporary-erase')"
                :key="action" :value="action">
                {{ actions[action] }}
              </option>
            </select>
          </label>
        </fieldset>
        <button class="control" type="button" @click="restoreDefaults">Restore default bindings</button>
      </template>
      <button class="control" type="button" @click="clearDetection">Clear pen and bindings</button>
      <p v-if="error" role="alert">{{ error }}</p>
    </template>
    <form method="dialog"><button class="control" type="submit" autofocus>Close Settings</button></form>
  </dialog>
</template>
