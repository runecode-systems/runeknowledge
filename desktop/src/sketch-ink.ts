export const WIDTH = 960;
export const HEIGHT = 600;
export const MAX_BYTES = 2 * 1024 * 1024;
export const MAX_STROKES = 128;
export const MAX_POINTS = 1024;
export const MAX_TOTAL_POINTS = 8192;
const HISTORY = 24;
export const UNITS = 10;
export const MIN_WIDTH = 14;
export const MAX_WIDTH = 74;
export const DEFAULT_PEN_WIDTH = 30;
const ERASER_RADIUS = 10 * UNITS;

export type Point = [x: number, y: number, width: number];
export type Run = readonly Point[];
export type Paint = readonly [color: string, width: number, opacity: 32 | 100];
export type PaintedStroke = readonly [...Paint, runs: readonly Run[]];
export type Stroke = Run | PaintedStroke;
export const MIN_PAINT_WIDTH = 10;
export const MAX_PAINT_WIDTH = 400;
export const MAX_SAMPLE_WIDTH = Math.round(MAX_PAINT_WIDTH * MAX_WIDTH / DEFAULT_PEN_WIDTH);
export const INK_COLOR = "#182525";

export function isPainted(stroke: Stroke): stroke is PaintedStroke {
  return typeof stroke[0] === "string";
}

export function runsOf(stroke: Stroke): readonly Run[] {
  return isPainted(stroke) ? stroke[3] : [stroke];
}

export function paintOrder(strokes: readonly Stroke[]) {
  const highlights: Stroke[] = [];
  const foreground: Stroke[] = [];
  for (const stroke of strokes) {
    (isPainted(stroke) && stroke[2] === 32 ? highlights : foreground).push(stroke);
  }
  return [...highlights, ...foreground];
}

export function pathOf(stroke: Stroke) {
  return runsOf(stroke).map(strokePath).join("");
}

export function fillOf(stroke: Stroke) {
  return isPainted(stroke) ? stroke[0] : INK_COLOR;
}

export function opacityOf(stroke: Stroke) {
  return isPainted(stroke) ? stroke[2] / 100 : 1;
}

export type InkTool = "draw" | "erase";
export type InkMode = "pen" | "mouse";

export function toolFor(event: Pick<PointerEvent, "pointerType" | "button" | "buttons">,
  mode: InkMode, tool: InkTool): InkTool | null {
  if (event.pointerType !== mode) return null;
  if (mode === "pen" && (event.button === 5 || (event.buttons & 32))) return "erase";
  return event.button === 0 ? tool : null;
}

export function sample(x: number, y: number, pressure: number | null, previousWidth = DEFAULT_PEN_WIDTH): Point {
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

function hits(stroke: Run, from: Point, to: Point) {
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
  active: {
    id: number; tool: InkTool; before: readonly Stroke[]; last: Point;
    paint: Paint; runs: Point[][]; count: number; limit: number; outside: boolean;
  } | null = null;
  past: (readonly Stroke[])[] = [];
  future: (readonly Stroke[])[] = [];

  constructor(strokes: readonly Stroke[] = []) {
    this.strokes = strokes;
  }

  get pointCount() {
    return this.strokes.reduce((total, stroke) => total + runsOf(stroke).reduce((count, run) => count + run.length, 0), 0);
  }

  get draft(): PaintedStroke | undefined {
    const active = this.active;
    if (active?.count) return [...active.paint, active.runs];
  }

  begin(id: number, tool: InkTool, point: Point, paint: Paint = [INK_COLOR, DEFAULT_PEN_WIDTH, 100]) {
    if (this.active) return false;
    if (tool === "draw" &&
        (this.strokes.length >= MAX_STROKES || this.pointCount >= MAX_TOTAL_POINTS)) {
      return false;
    }
    this.active = {
      id, tool, before: this.strokes, last: point, outside: false,
      paint, runs: tool === "draw" ? [[point]] : [], count: tool === "draw" ? 1 : 0,
      limit: Math.min(MAX_POINTS, MAX_TOTAL_POINTS - this.pointCount),
    };
    if (tool === "erase") this.erase(point, point);
    return true;
  }

  leave(id: number) {
    const active = this.active;
    if (active?.id !== id || active.outside) return;
    active.outside = true;
  }

  move(id: number, point: Point) {
    const active = this.active;
    if (active?.id !== id) return false;
    if (active.outside) {
      if (active.tool === "draw" && active.count >= active.limit) return false;
      active.outside = false;
      active.last = point;
      if (active.tool === "erase") this.erase(point, point);
      else {
        active.runs.push([point]);
        active.count++;
      }
      return true;
    }
    if (point.every((value, index) => value === active.last[index])) return true;
    if (active.tool === "erase") {
      this.erase(active.last, point);
    } else if (active.count < active.limit) {
      active.runs.at(-1)!.push(point);
      active.count++;
    }
    active.last = point;
    return true;
  }

  erase(from: Point, to: Point) {
    let changed = false;
    const remaining: Stroke[] = [];
    for (const stroke of this.strokes) {
      const runs = runsOf(stroke);
      const kept = runs.filter(run => !hits(run, from, to));
      if (kept.length === runs.length) {
        remaining.push(stroke);
      } else {
        changed = true;
        if (kept.length && isPainted(stroke)) {
          remaining.push([stroke[0], stroke[1], stroke[2], kept]);
        }
      }
    }
    if (changed) this.strokes = remaining;
  }

  // End and interruption both preserve visible work as one undo step.
  finish(id: number) {
    const active = this.active;
    if (active?.id !== id) return false;
    const draft = this.draft;
    this.active = null;
    if (draft) this.strokes = [...this.strokes, draft];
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
export function strokePath(stroke: Run) {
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
