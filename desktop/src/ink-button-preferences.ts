import { ref, shallowRef } from "vue";
import { defaults, readPenPreferences, type Bindings, type PenMapping, type VerifiedPen } from "./pen-buttons";

const storageKey = "runeknowledge.ink-buttons.v1";
function load() {
  try { return readPenPreferences(globalThis.localStorage?.getItem(storageKey) ?? null); }
  catch { return undefined; }
}

const saved = load();
let mapping: PenMapping | undefined = saved?.mapping;
export const penBindings = ref<Bindings>(saved?.bindings ?? defaults());
// Saved preferences cannot prove what today's driver is delivering.
export const verifiedPen = shallowRef<VerifiedPen>();
export const inkSettingsOpen = ref(false);

export function verifyPen(pen: VerifiedPen) {
  if (mapping?.name !== pen.name || mapping.buttons.some((button, index) => button !== pen.buttons[index])) {
    penBindings.value = defaults();
  }
  mapping = { name: pen.name, buttons: pen.buttons };
  verifiedPen.value = pen;
  return savePenPreferences();
}

export function savePenPreferences() {
  try {
    if (mapping) localStorage.setItem(storageKey, JSON.stringify({
      version: 1, mapping, bindings: penBindings.value,
    }));
    else localStorage.removeItem(storageKey);
    return true;
  } catch {
    return false;
  }
}

export function clearPenPreferences() {
  verifiedPen.value = undefined;
  mapping = undefined;
  penBindings.value = defaults();
  return savePenPreferences();
}
