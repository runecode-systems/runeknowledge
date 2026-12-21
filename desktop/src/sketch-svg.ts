import {
  HEIGHT, MAX_BYTES, MAX_PAINT_WIDTH, MAX_POINTS, MAX_SAMPLE_WIDTH, MAX_STROKES,
  MAX_TOTAL_POINTS, MAX_WIDTH, MIN_PAINT_WIDTH, MIN_WIDTH, UNITS, WIDTH,
  fillOf, isPainted, opacityOf, paintOrder, pathOf, type Run, type Stroke,
} from "./sketch-ink.ts";
import { decodeLegacy, encodeLegacy, SVG_NS } from "./sketch-svg-legacy.ts";

const OPEN = `<svg xmlns="${SVG_NS}" viewBox="0 0 ${WIDTH} ${HEIGHT}">\n` +
  '<metadata id="runeknowledge-ink-v2">';
const END_METADATA = "</metadata>\n";
const PAPER_ID = "runeknowledge-ink-paper";
const PAPER_CLIP = `<defs><clipPath id="${PAPER_ID}" clipPathUnits="userSpaceOnUse">` +
  `<rect x="0" y="0" width="${WIDTH}" height="${HEIGHT}"/></clipPath></defs>\n`;

export function encode(strokes: readonly Stroke[]) {
  const legacy = strokes.filter((stroke): stroke is Run => !isPainted(stroke));
  if (legacy.length === strokes.length) return encodeLegacy(legacy);
  const ordered = paintOrder(strokes);
  const paths = ordered.map(stroke =>
    `<path fill="${fillOf(stroke)}" opacity="${opacityOf(stroke)}" clip-path="url(#${PAPER_ID})" d="${pathOf(stroke)}"/>\n`).join("");
  return OPEN + JSON.stringify(ordered) + END_METADATA + PAPER_CLIP + paths + "</svg>\n";
}

function integerIn(value: unknown, min: number, max: number) {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

export function decode(source: unknown): readonly Stroke[] {
  if (typeof source !== "string" || !source.startsWith(OPEN)) return decodeLegacy(source);
  const unsupported = new Error("This sketch is outside the supported SVG format or size.");
  if (source.length > MAX_BYTES) throw unsupported;
  const end = source.indexOf(END_METADATA, OPEN.length);
  if (end === -1 || end - OPEN.length > MAX_TOTAL_POINTS * 18 + MAX_STROKES * 24 + 2) throw unsupported;
  const metadata = source.slice(OPEN.length, end);
  // Reject other syntax and cap array depth before handing the data to JSON.parse.
  let depth = 0;
  for (const char of metadata) {
    if (char === "[") {
      if (++depth > 5) throw unsupported;
    } else if (char === "]") {
      if (--depth < 0) throw unsupported;
    } else if (!'0123456789abcdef,#"'.includes(char)) {
      throw unsupported;
    }
  }
  const strokes: unknown = JSON.parse(metadata);
  if (!Array.isArray(strokes) || strokes.length > MAX_STROKES) throw unsupported;
  let total = 0;
  for (const stroke of strokes) {
    if (!Array.isArray(stroke)) throw unsupported;
    const painted = typeof stroke[0] === "string";
    const [color, width, opacity, segments] = stroke;
    if (painted && (stroke.length !== 4 || !/^#[0-9a-f]{6}$/.test(color) ||
      !integerIn(width, MIN_PAINT_WIDTH, MAX_PAINT_WIDTH) || (opacity !== 32 && opacity !== 100))) {
      throw unsupported;
    }
    const runs: unknown = painted ? segments : [stroke];
    if (!Array.isArray(runs) || !runs.length) throw unsupported;
    let count = 0;
    for (const run of runs) {
      if (!Array.isArray(run) || !run.length) throw unsupported;
      count += run.length;
      total += run.length;
      if (count > MAX_POINTS || total > MAX_TOTAL_POINTS) throw unsupported;
      for (const point of run) {
        if (!Array.isArray(point) || point.length !== 3 ||
          !integerIn(point[0], 0, WIDTH * UNITS) || !integerIn(point[1], 0, HEIGHT * UNITS) ||
          !integerIn(point[2], painted ? 5 : MIN_WIDTH, painted ? MAX_SAMPLE_WIDTH : MAX_WIDTH) ||
          (painted && opacity === 32 && point[2] !== width)) throw unsupported;
      }
    }
  }
  const validated = strokes as Stroke[];
  if (encode(validated) !== source) throw unsupported;
  return validated;
}
