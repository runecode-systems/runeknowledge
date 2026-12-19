import { Sketch, SVG_NS, MAX_BYTES, decode, encode, sample, strokePath, toolFor } from "./ink.mjs";

const byId = id => document.getElementById(id);
const sketch = new Sketch();
const surface = byId("surface");
const committed = byId("committed");
const draft = byId("draft");
const input = byId("input");
const open = byId("open");
const undo = byId("undo");
const redo = byId("redo");
let tool = "draw";
let rendered = sketch.strokes;
let openRequest = 0;

function status(message) {
  byId("status").textContent = message;
}

function render() {
  if (rendered !== sketch.strokes) {
    committed.replaceChildren(...sketch.strokes.map(stroke => {
      const path = document.createElementNS(SVG_NS, "path");
      path.setAttribute("d", strokePath(stroke));
      return path;
    }));
    rendered = sketch.strokes;
  }
  draft.setAttribute("d", sketch.active ? strokePath(sketch.active.points) : "");
  undo.disabled = !!sketch.active || !sketch.past.length;
  redo.disabled = !!sketch.active || !sketch.future.length;
}

function pointFor(event, inverse, previousWidth) {
  const point = new DOMPoint(event.clientX, event.clientY).matrixTransform(inverse);
  if (!Number.isFinite(point.x) || !Number.isFinite(point.y)) return null;
  return sample(point.x, point.y, event.pointerType === "pen" ? event.pressure : 0, previousWidth);
}

function release(id) {
  if (surface.hasPointerCapture(id)) surface.releasePointerCapture(id);
}

function finish(id, message) {
  if (!sketch.finish(id)) return;
  render();
  if (message) status(message);
}

function interrupt() {
  if (!sketch.active) return;
  const { id } = sketch.active;
  finish(id, "Input interrupted. Visible edits kept.");
  release(id);
}

surface.addEventListener("pointerdown", event => {
  const selected = toolFor(event, input.value, tool);
  if (!selected || sketch.active) return;
  const inverse = surface.getScreenCTM()?.inverse();
  const point = inverse && pointFor(event, inverse);
  if (!point) return;
  try {
    surface.setPointerCapture(event.pointerId);
  } catch {
    status("Pointer capture unavailable. Try a fresh contact.");
    return;
  }
  if (!sketch.begin(event.pointerId, selected, point)) {
    release(event.pointerId);
    status("Sketch limit reached. Erase a stroke to make room.");
    return;
  }
  event.preventDefault();
  status("");
  render();
});

function move(event, useCoalesced = true) {
  const active = sketch.active;
  if (active?.id !== event.pointerId) return;
  const inverse = surface.getScreenCTM()?.inverse();
  if (!inverse) {
    interrupt();
    return;
  }
  const events = useCoalesced ? event.getCoalescedEvents?.() : null;
  for (const detail of events?.length ? events : [event]) {
    const point = pointFor(detail, inverse, active.last[2]);
    if (point) sketch.move(event.pointerId, point);
  }
  if (active.tool === "draw" && active.points.length === active.limit) {
    finish(event.pointerId, "Stroke limit reached. Lift and start a new stroke.");
    release(event.pointerId);
    return;
  }
  render();
}

surface.addEventListener("pointermove", move);
surface.addEventListener("pointerup", event => {
  move(event, false);
  finish(event.pointerId);
});
surface.addEventListener("pointercancel", event => {
  finish(event.pointerId, "Input canceled. Visible edits kept.");
});
surface.addEventListener("lostpointercapture", event => {
  finish(event.pointerId, "Pointer capture lost. Visible edits kept.");
});
surface.addEventListener("contextmenu", event => event.preventDefault());
window.addEventListener("blur", interrupt);
window.addEventListener("resize", interrupt);
document.addEventListener("visibilitychange", () => {
  if (document.hidden) interrupt();
});

for (const name of ["draw", "erase"]) {
  byId(name).addEventListener("click", () => {
    interrupt();
    tool = name;
    byId("draw").setAttribute("aria-pressed", tool === "draw");
    byId("erase").setAttribute("aria-pressed", tool === "erase");
  });
}
input.addEventListener("change", () => {
  interrupt();
  status(input.value === "pen" ? "Pen only." : "Mouse or trackpad.");
});
undo.addEventListener("click", () => {
  sketch.undo();
  render();
});
redo.addEventListener("click", () => {
  sketch.redo();
  render();
});
byId("save").addEventListener("click", () => {
  interrupt();
  const url = URL.createObjectURL(new Blob([encode(sketch.strokes)], { type: "image/svg+xml" }));
  const link = document.createElement("a");
  link.href = url;
  link.download = "runeknowledge-scratch.svg";
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
  status("SVG download requested.");
});
open.addEventListener("change", async () => {
  const file = open.files[0];
  open.value = "";
  if (!file) return;
  const request = ++openRequest;
  const before = sketch.strokes;
  try {
    if (file.size > MAX_BYTES) throw new Error("file too large");
    const strokes = decode(new Uint8Array(await file.arrayBuffer()));
    if (request !== openRequest) return;
    if (sketch.active || sketch.strokes !== before) {
      status("Open skipped because the sketch changed while reading.");
      return;
    }
    sketch.reopen(strokes);
    render();
    status("Opened SVG. Stroke groups are editable.");
  } catch {
    if (request === openRequest) {
      status("Open refused. Choose an unchanged SVG from this prototype within the size limit.");
    }
  }
});
