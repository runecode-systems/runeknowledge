import { ref, shallowRef } from "vue";
import { bindingsFor, readPenPreferences, type Binding, type PenPreferences, type VerifiedPen } from "./pen-buttons";

const storageKey = "runeknowledge.ink-buttons.v1";
function load() {
  try { return readPenPreferences(globalThis.localStorage?.getItem(storageKey) ?? null); }
  catch { return undefined; }
}

const saved = load();
let mapping: PenPreferences["mapping"] | undefined = saved?.mapping;
export const penBindings = ref<Binding[]>(saved?.bindings ?? []);
// Saved preferences cannot prove what today's driver is delivering.
export const verifiedPen = shallowRef<VerifiedPen>();
export const inkSettingsOpen = ref(false);

export function verifyPen(pen: VerifiedPen) {
  penBindings.value = bindingsFor(pen, mapping && { mapping, bindings: penBindings.value });
  mapping = pen;
  verifiedPen.value = pen;
  return savePenPreferences();
}

export function savePenPreferences() {
  try {
    if (mapping) localStorage.setItem(storageKey, JSON.stringify({
      version: 3, mapping: { name: mapping.name, buttons: mapping.buttons }, bindings: penBindings.value,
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
  penBindings.value = [];
  return savePenPreferences();
}
