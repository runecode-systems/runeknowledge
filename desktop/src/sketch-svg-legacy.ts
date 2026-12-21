import { WIDTH, HEIGHT, MAX_BYTES, MAX_STROKES, MAX_POINTS, MAX_TOTAL_POINTS, MIN_WIDTH, MAX_WIDTH, UNITS, strokePath, type Run } from "./sketch-ink.ts";

export const SVG_NS = "http://www.w3.org/2000/svg";
const OPEN = `<svg xmlns="${SVG_NS}" viewBox="0 0 ${WIDTH} ${HEIGHT}" fill="#182525">\n` +
  '<metadata id="runeknowledge-stylus-v1">';
const END_METADATA = "</metadata>\n";

export function encodeLegacy(strokes: readonly Run[]) {
  const paths = strokes.map(stroke => `<path d="${strokePath(stroke)}"/>\n`).join("");
  return OPEN + JSON.stringify(strokes) + END_METADATA + paths + "</svg>\n";
}

function integerIn(value: unknown, min: number, max: number) {
  return typeof value === "number" && Number.isInteger(value) && value >= min && value <= max;
}

export function decodeLegacy(source: unknown): readonly Run[] {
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
  const validated = strokes as Run[];
  if (encodeLegacy(validated) !== source) throw new Error(unsupported);
  return validated;
}
