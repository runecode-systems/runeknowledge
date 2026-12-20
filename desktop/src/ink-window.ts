export type InkBox = { x: number; y: number; width: number; height: number };
export type Corner = "nw" | "ne" | "sw" | "se";
const margin = 12;

function clamp(value: number, min: number, max: number) {
  return Math.min(Math.max(value, min), Math.max(min, max));
}

export function fitInkBox(box: InkBox, width: number, height: number): InkBox {
  const availableWidth = Math.max(1, width - 2 * margin);
  const availableHeight = Math.max(1, height - 2 * margin);
  const w = clamp(box.width, Math.min(360, availableWidth), availableWidth);
  const h = clamp(box.height, Math.min(300, availableHeight), availableHeight);
  return { x: clamp(box.x, margin, width - margin - w), y: clamp(box.y, margin, height - margin - h), width: w, height: h };
}

export function adjustInkBox(box: InkBox, width: number, height: number, dx: number, dy: number, corner?: Corner): InkBox {
  if (!corner) return fitInkBox({ ...box, x: box.x + dx, y: box.y + dy }, width, height);
  const left = corner.endsWith("w");
  const top = corner.startsWith("n");
  const minWidth = Math.min(360, Math.max(1, width - 2 * margin));
  const minHeight = Math.min(300, Math.max(1, height - 2 * margin));
  const w = clamp(box.width + dx * (left ? -1 : 1), minWidth,
    left ? box.x + box.width - margin : width - box.x - margin);
  const h = clamp(box.height + dy * (top ? -1 : 1), minHeight,
    top ? box.y + box.height - margin : height - box.y - margin);
  return { x: box.x + (left ? box.width - w : 0), y: box.y + (top ? box.height - h : 0), width: w, height: h };
}

export function startInkBox(anchor: { left: number; top: number; bottom: number }, width: number, height: number): InkBox {
  const w = Math.min(660, width * .78);
  const preferred = Math.min(510, height * .8);
  const below = height - anchor.bottom - 2 * margin;
  const above = anchor.top - 2 * margin;
  const under = below >= preferred || (above < preferred && below >= above);
  const room = under ? below : above;
  const h = room >= 300 ? Math.min(preferred, room) : preferred;
  const y = under ? anchor.bottom + margin : anchor.top - margin - h;
  return fitInkBox({ x: anchor.left, y, width: w, height: h }, width, height);
}

export function textareaInkAnchor(input: HTMLTextAreaElement) {
  const box = input.getBoundingClientRect?.();
  if (!box || !input.ownerDocument.createElement) return box;
  const style = window.getComputedStyle(input);
  const mirror = input.ownerDocument.createElement("div");
  mirror.style.cssText = "position:fixed;visibility:hidden;pointer-events:none;overflow:hidden;white-space:pre-wrap;overflow-wrap:break-word;box-sizing:border-box";
  for (const key of ["font", "lineHeight", "letterSpacing", "tabSize", "padding", "border", "textAlign", "direction"] as const) {
    mirror.style[key] = style[key];
  }
  // clientWidth excludes the scrollbar, which affects wrapping.
  mirror.style.width = `${input.clientWidth + input.clientLeft + (parseFloat(style.borderRightWidth) || 0)}px`;
  mirror.style.left = `${box.left - input.scrollLeft}px`;
  mirror.style.top = `${box.top - input.scrollTop}px`;
  const end = input.selectionEnd ?? 0;
  const caret = input.ownerDocument.createElement("span");
  caret.textContent = "\u200b";
  mirror.append(input.value.slice(0, end), caret, input.value.slice(end));
  input.ownerDocument.body.append(mirror);
  try {
    const rect = caret.getBoundingClientRect();
    const left = clamp(rect.left, box.left, box.right);
    return { left, top: clamp(rect.top, box.top, box.bottom), bottom: clamp(rect.bottom, box.top, box.bottom) };
  } finally {
    mirror.remove();
  }
}
