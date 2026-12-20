import { shallowRef } from "vue";
import { DEFAULT_PEN_WIDTH, INK_COLOR, MAX_PAINT_WIDTH, MIN_PAINT_WIDTH, type Paint } from "./sketch-ink.ts";

export const tools = ["Ballpoint", "Fountain", "Highlighter"] as const;
export type PaintTool = typeof tools[number];
type Style = { color: string; width: number };
type Preferences = {
  tool: PaintTool;
  pen: "Ballpoint" | "Fountain";
  styles: Record<PaintTool, Style>;
  pins: string[];
  recents: string[];
};

const key = "runeknowledge.ink.preferences.v1";
const defaults: Preferences = {
  tool: "Fountain",
  pen: "Fountain",
  styles: {
    Ballpoint: { color: INK_COLOR, width: DEFAULT_PEN_WIDTH },
    Fountain: { color: INK_COLOR, width: DEFAULT_PEN_WIDTH },
    Highlighter: { color: "#f5c744", width: 180 },
  },
  pins: [INK_COLOR, "#2357b5", "#b7343a", "#237753", "#7544a8", "#f5c744"],
  recents: [],
};

export function hexColor(value: unknown): value is string {
  return typeof value === "string" && value.length === 7 && /^#[0-9a-f]{6}$/.test(value);
}

function isTool(value: unknown): value is PaintTool {
  return tools.some(tool => tool === value);
}

export function loadPreferences(storage?: Pick<Storage, "getItem">): Preferences {
  try {
    const saved = JSON.parse((storage ?? globalThis.localStorage).getItem(key) ?? "null");
    const result: Preferences = { ...defaults, styles: { ...defaults.styles } };
    if (isTool(saved?.tool)) result.tool = saved.tool;
    if (saved?.pen === "Ballpoint" || saved?.pen === "Fountain") result.pen = saved.pen;
    for (const tool of tools) {
      const style = saved?.styles?.[tool];
      if (hexColor(style?.color) && Number.isInteger(style.width) &&
        style.width >= MIN_PAINT_WIDTH && style.width <= MAX_PAINT_WIDTH) {
        result.styles[tool] = { color: style.color, width: style.width };
      }
    }
    if (Array.isArray(saved?.pins) && saved.pins.length === 6 && saved.pins.every(hexColor)) {
      result.pins = saved.pins;
    }
    if (Array.isArray(saved?.recents)) {
      result.recents = [...new Set<string>(saved.recents.filter(hexColor))].slice(0, 10);
    }
    return result;
  } catch {
    return defaults;
  }
}

export const preferences = shallowRef(loadPreferences());

function save(value: Preferences) {
  preferences.value = value;
  try { globalThis.localStorage.setItem(key, JSON.stringify(value)); } catch { /* Session-only storage. */ }
}

export function selectPaint(tool: PaintTool) {
  const current = preferences.value;
  save({ ...current, tool, pen: tool === "Highlighter" ? current.pen : tool });
}

export function currentPaint(): Paint {
  const { tool, styles } = preferences.value;
  return [styles[tool].color, styles[tool].width, tool === "Highlighter" ? 32 : 100];
}

export function updateStyle(change: Partial<Style>) {
  const current = preferences.value;
  const { tool, styles } = current;
  save({ ...current, styles: { ...styles, [tool]: { ...styles[tool], ...change } } });
}

export function replacePin(index: number, color: string) {
  const current = preferences.value;
  save({ ...current, pins: current.pins.map((pin, slot) => slot === index ? color : pin) });
}

export function movePin(index: number, offset: -1 | 1) {
  const current = preferences.value;
  const pins = [...current.pins];
  const target = index + offset;
  if (target < 0 || target >= pins.length) return;
  [pins[index], pins[target]] = [pins[target]!, pins[index]!];
  save({ ...current, pins });
}

export function rememberColor(color: string) {
  const current = preferences.value;
  save({ ...current, recents: [color, ...current.recents.filter(recent => recent !== color)].slice(0, 10) });
}
