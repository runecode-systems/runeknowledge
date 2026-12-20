export const WIDTH = 960;
export const HEIGHT = 600;
export const MAX_BYTES = 2 * 1024 * 1024;
export const MAX_STROKES = 128;
export const MAX_POINTS = 1024;
export const MAX_TOTAL_POINTS = 8192;
const HISTORY = 24;
const UNITS = 10;
const MIN_WIDTH = 14;
const MAX_WIDTH = 74;
const MOUSE_WIDTH = 30;
const ERASER_RADIUS = 10 * UNITS;

export function toolFor(event, mode, tool) {
  if (event.pointerType !== mode) return null;
  if (mode === "pen" && (event.button === 5 || (event.buttons & 32))) return "erase";
  return event.button === 0 ? tool : null;
}

export function sample(x, y, pressure, previousWidth = MOUSE_WIDTH) {
  const width = Number.isFinite(pressure) && pressure > 0
    ? Math.round(MIN_WIDTH + Math.min(1, pressure) * (MAX_WIDTH - MIN_WIDTH))
    : previousWidth;
  return [
    Math.round(Math.max(0, Math.min(WIDTH, x)) * UNITS),
    Math.round(Math.max(0, Math.min(HEIGHT, y)) * UNITS),
    width,
  ];
}

function distanceToSegment([x, y], [ax, ay], [bx, by]) {
  const dx = bx - ax;
  const dy = by - ay;
  const lengthSquared = dx * dx + dy * dy;
  const t = lengthSquared
    ? Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / lengthSquared))
    : 0;
  return Math.hypot(x - ax - t * dx, y - ay - t * dy);
}

function side([ax, ay], [bx, by], [x, y]) {
  return (bx - ax) * (y - ay) - (by - ay) * (x - ax);
}

function hits(stroke, from, to) {
  return stroke.some((end, index) => {
    const start = stroke[Math.max(0, index - 1)];
    const radius = ERASER_RADIUS + Math.max(start[2], end[2]) / 2;
    return (side(start, end, from) * side(start, end, to) < 0 &&
            side(from, to, start) * side(from, to, end) < 0) ||
      Math.min(
        distanceToSegment(start, from, to), distanceToSegment(end, from, to),
        distanceToSegment(from, start, end), distanceToSegment(to, start, end),
      ) <= radius;
  });
}

export class Sketch {
  strokes = [];
  active = null;
  past = [];
  future = [];

  get pointCount() {
    return this.strokes.reduce((total, stroke) => total + stroke.length, 0);
  }

  begin(id, tool, point) {
    if (this.active) return false;
    if (tool === "draw" &&
        (this.strokes.length >= MAX_STROKES || this.pointCount >= MAX_TOTAL_POINTS)) {
      return false;
    }
    this.active = {
      id, tool, before: this.strokes, last: point,
      points: tool === "draw" ? [point] : [],
      limit: Math.min(MAX_POINTS, MAX_TOTAL_POINTS - this.pointCount),
    };
    if (tool === "erase") this.erase(point, point);
    return true;
  }

  move(id, point) {
    const active = this.active;
    if (active?.id !== id) return;
    if (point.every((value, index) => value === active.last[index])) return;
    if (active.tool === "erase") {
      this.erase(active.last, point);
    } else if (active.points.length < active.limit) {
      active.points.push(point);
    }
    active.last = point;
  }

  erase(from, to) {
    const remaining = this.strokes.filter(stroke => !hits(stroke, from, to));
    if (remaining.length !== this.strokes.length) this.strokes = remaining;
  }

  // End and interruption both preserve visible work as one undo step.
  finish(id) {
    const active = this.active;
    if (active?.id !== id) return false;
    this.active = null;
    if (active.tool === "draw") this.strokes = [...this.strokes, active.points];
    if (active.before !== this.strokes) {
      this.past.push(active.before);
      if (this.past.length > HISTORY) this.past.shift();
      this.future = [];
    }
    return true;
  }

  undo() {
    if (this.active || !this.past.length) return;
    this.future.push(this.strokes);
    this.strokes = this.past.pop();
  }

  redo() {
    if (this.active || !this.future.length) return;
    this.past.push(this.strokes);
    this.strokes = this.future.pop();
  }

  reopen(strokes) {
    this.active = null;
    this.strokes = strokes;
    this.past = [];
    this.future = [];
  }
}

const number = value => (value / UNITS).toFixed(3);
const xy = (x, y) => `${number(x)} ${number(y)}`;

// Rounded samples join tapered strips. Each stroke is a single filled path.
export function strokePath(stroke) {
  return stroke.map(([x, y, width], index) => {
    const r = width / 2;
    const arc = `A${xy(r, r)} 0 0 1 `;
    const dot = `M${xy(x - r, y)}${arc}${xy(x + r, y)}${arc}${xy(x - r, y)}Z`;
    if (!index) return dot;
    const [ax, ay, aw] = stroke[index - 1];
    const dx = x - ax;
    const dy = y - ay;
    const length = Math.sqrt(dx * dx + dy * dy);
    if (!length) return dot;
    const nx = -dy / length;
    const ny = dx / length;
    const ar = aw / 2;
    return dot + `M${xy(ax - nx * ar, ay - ny * ar)}L${xy(x - nx * r, y - ny * r)}` +
      `L${xy(x + nx * r, y + ny * r)}L${xy(ax + nx * ar, ay + ny * ar)}Z`;
  }).join("");
}

export const SVG_NS = "http://www.w3.org/2000/svg";
const OPEN = `<svg xmlns="${SVG_NS}" viewBox="0 0 ${WIDTH} ${HEIGHT}" fill="#182525">\n` +
  '<metadata id="runeknowledge-stylus-v1">';
const END_METADATA = "</metadata>\n";

export function encode(strokes) {
  const paths = strokes.map(stroke => `<path d="${strokePath(stroke)}"/>\n`).join("");
  return OPEN + JSON.stringify(strokes) + END_METADATA + paths + "</svg>\n";
}

function integerIn(value, min, max) {
  return Number.isInteger(value) && value >= min && value <= max;
}

export function decode(bytes) {
  if (bytes.byteLength > MAX_BYTES) throw new Error("SVG exceeds the file size limit.");
  const unsupported = "This file is not an original SVG from this prototype.";
  // Preserve a BOM in the decoded text so equality rejects it too.
  const source = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes);
  const end = source.indexOf(END_METADATA, OPEN.length);
  if (!source.startsWith(OPEN) || end === -1) throw new Error(unsupported);
  const metadata = source.slice(OPEN.length, end);
  // The numeric grammar needs at most three open array levels. Reject other
  // syntax before JSON.parse and bound even malformed input by MAX_BYTES.
  let depth = 0;
  for (const char of metadata) {
    if (char === "[") {
      if (++depth > 3) throw new Error(unsupported);
    } else if (char === "]") {
      if (--depth < 0) throw new Error(unsupported);
    } else if (!"0123456789,".includes(char)) {
      throw new Error(unsupported);
    }
  }
  const strokes = JSON.parse(metadata);
  if (!Array.isArray(strokes) || strokes.length > MAX_STROKES) throw new Error(unsupported);
  let total = 0;
  for (const stroke of strokes) {
    if (!Array.isArray(stroke) || !stroke.length || stroke.length > MAX_POINTS) {
      throw new Error(unsupported);
    }
    total += stroke.length;
    if (total > MAX_TOTAL_POINTS) throw new Error(unsupported);
    for (const point of stroke) {
      if (!Array.isArray(point) || point.length !== 3 ||
          !integerIn(point[0], 0, WIDTH * UNITS) ||
          !integerIn(point[1], 0, HEIGHT * UNITS) ||
          !integerIn(point[2], MIN_WIDTH, MAX_WIDTH)) {
        throw new Error(unsupported);
      }
    }
  }
  if (encode(strokes) !== source) throw new Error(unsupported);
  return strokes;
}
