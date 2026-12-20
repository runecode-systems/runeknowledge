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

export type Point = [x: number, y: number, width: number];
export type Stroke = readonly Point[];
export type InkTool = "draw" | "erase";
export type InkMode = "pen" | "mouse";

export function toolFor(event: Pick<PointerEvent, "pointerType" | "button" | "buttons">,
  mode: InkMode, tool: InkTool): InkTool | null {
  if (event.pointerType !== mode) return null;
  if (mode === "pen" && (event.button === 5 || (event.buttons & 32))) return "erase";
  return event.button === 0 ? tool : null;
}

export function sample(x: number, y: number, pressure: number | null, previousWidth = MOUSE_WIDTH): Point {
  const width = pressure !== null && Number.isFinite(pressure) && pressure >= 0
    ? Math.round(MIN_WIDTH + Math.min(1, pressure) * (MAX_WIDTH - MIN_WIDTH))
    : previousWidth;
  return [
    Math.round(Math.max(0, Math.min(WIDTH, x)) * UNITS),
    Math.round(Math.max(0, Math.min(HEIGHT, y)) * UNITS),
    width,
  ];
}

function distanceToSegment([x, y]: Point, [ax, ay]: Point, [bx, by]: Point) {
  const dx = bx - ax;
  const dy = by - ay;
  const lengthSquared = dx * dx + dy * dy;
  const t = lengthSquared
    ? Math.max(0, Math.min(1, ((x - ax) * dx + (y - ay) * dy) / lengthSquared))
    : 0;
  return Math.hypot(x - ax - t * dx, y - ay - t * dy);
}

function side([ax, ay]: Point, [bx, by]: Point, [x, y]: Point) {
  return (bx - ax) * (y - ay) - (by - ay) * (x - ax);
}

function hits(stroke: Stroke, from: Point, to: Point) {
  return stroke.some((end, index) => {
    const start = stroke[Math.max(0, index - 1)]!;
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
  strokes: readonly Stroke[];
  active: { id: number; tool: InkTool; before: readonly Stroke[]; last: Point; points: Point[]; limit: number; outside: boolean } | null = null;
  past: (readonly Stroke[])[] = [];
  future: (readonly Stroke[])[] = [];

  constructor(strokes: readonly Stroke[] = []) {
    this.strokes = strokes;
  }

  get pointCount() {
    return this.strokes.reduce((total, stroke) => total + stroke.length, 0);
  }

  begin(id: number, tool: InkTool, point: Point) {
    if (this.active) return false;
    if (tool === "draw" &&
        (this.strokes.length >= MAX_STROKES || this.pointCount >= MAX_TOTAL_POINTS)) {
      return false;
    }
    this.active = {
      id, tool, before: this.strokes, last: point, outside: false,
      points: tool === "draw" ? [point] : [],
      limit: Math.min(MAX_POINTS, MAX_TOTAL_POINTS - this.pointCount),
    };
    if (tool === "erase") this.erase(point, point);
    return true;
  }

  leave(id: number) {
    const active = this.active;
    if (active?.id !== id || active.outside) return;
    active.outside = true;
    if (active.tool === "draw") {
      this.strokes = [...this.strokes, active.points];
      active.points = [];
      active.limit = Math.min(MAX_POINTS, MAX_TOTAL_POINTS - this.pointCount);
    }
  }

  move(id: number, point: Point) {
    const active = this.active;
    if (active?.id !== id) return false;
    if (active.outside) {
      if (active.tool === "draw" && (this.strokes.length >= MAX_STROKES || !active.limit)) return false;
      active.outside = false;
      active.last = point;
      if (active.tool === "erase") this.erase(point, point);
      else active.points.push(point);
      return true;
    }
    if (point.every((value, index) => value === active.last[index])) return true;
    if (active.tool === "erase") {
      this.erase(active.last, point);
    } else if (active.points.length < active.limit) {
      active.points.push(point);
    }
    active.last = point;
    return true;
  }

  erase(from: Point, to: Point) {
    const remaining = this.strokes.filter(stroke => !hits(stroke, from, to));
    if (remaining.length !== this.strokes.length) this.strokes = remaining;
  }

  // End and interruption both preserve visible work as one undo step.
  finish(id: number) {
    const active = this.active;
    if (active?.id !== id) return false;
    this.active = null;
    if (active.points.length) this.strokes = [...this.strokes, active.points];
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
    this.strokes = this.past.pop()!;
  }

  redo() {
    if (this.active || !this.future.length) return;
    this.past.push(this.strokes);
    this.strokes = this.future.pop()!;
  }
}

const number = (value: number) => (value / UNITS).toFixed(3);
const xy = (x: number, y: number) => `${number(x)} ${number(y)}`;

// Rounded samples join tapered strips. Each stroke is a single filled path.
export function strokePath(stroke: Stroke) {
  return stroke.map(([x, y, width], index) => {
    const r = width / 2;
    const arc = `A${xy(r, r)} 0 0 1 `;
    const dot = `M${xy(x - r, y)}${arc}${xy(x + r, y)}${arc}${xy(x - r, y)}Z`;
    if (!index) return dot;
    const [ax, ay, aw] = stroke[index - 1]!;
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

export function encode(strokes: readonly Stroke[]) {
  const paths = strokes.map(stroke => `<path d="${strokePath(stroke)}"/>\n`).join("");
  return OPEN + JSON.stringify(strokes) + END_METADATA + paths + "</svg>\n";
}

function integerIn(value: unknown, min: number, max: number) {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

export function decode(source: unknown): readonly Stroke[] {
  // The canonical form is ASCII. Cap UTF-16 length before checking it.
  const unsupported = "This sketch is outside the supported SVG format or size.";
  if (typeof source !== "string" || source.length > MAX_BYTES) throw new Error(unsupported);
  const end = source.indexOf(END_METADATA, OPEN.length);
  if (!source.startsWith(OPEN) || end === -1) throw new Error(unsupported);
  const metadata = source.slice(OPEN.length, end);
  // The numeric grammar needs at most three open array levels. Reject other
  // syntax and cap allocation before JSON.parse.
  if (metadata.length > MAX_TOTAL_POINTS * 15 + MAX_STROKES * 2 + 2) throw new Error(unsupported);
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
  const strokes: unknown = JSON.parse(metadata);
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
  const validated = strokes as Stroke[];
  if (encode(validated) !== source) throw new Error(unsupported);
  return validated;
}
