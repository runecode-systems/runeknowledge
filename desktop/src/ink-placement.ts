import { splitsSurrogate } from "./markdown-edit";
import { inkReferences, markdownInkLines, validInkAnchor, type InkReference } from "./sketch-reference";

export type InkRange = { from: number; to: number };
export type InkAnchor = { left: number; top: number; bottom: number };
export type InkPosition = InkRange & { anchor: InkAnchor };
export type InkPlacementLine = InkRange & {
  text: string;
  inert: boolean;
  parts: (InkRange & { text: string; ink?: InkReference })[];
  protected: InkRange[];
};

function overlap({ from, to }: InkRange, blocked: InkRange) {
  return from === to ? blocked.from < from && from < blocked.to : from < blocked.to && to > blocked.from;
}

function destinationEnd(text: string, start: number) {
  let depth = 1;
  let quote = "";
  for (let i = start; i < text.length; i++) {
    const char = text[i]!;
    if (char === "\\") { i++; continue; }
    if (quote) {
      if (char === quote) quote = "";
    } else if (char === "<" && i === start) {
      quote = ">";
    } else if (depth === 1 && (char === '"' || char === "'") && /[ \t]/.test(text[i - 1] ?? "")) {
      quote = char;
    } else if (char === "(") {
      depth++;
    } else if (char === ")" && --depth === 0) {
      return i + 1;
    }
  }
  return 0;
}

export function inkPlacementLines(source: string): InkPlacementLine[] {
  const lines = markdownInkLines(source);
  const references = inkReferences(source, lines);
  const rows: InkPlacementLine[] = [];
  let index = 0;
  for (const { from: offset, to: end, text, literal, quoteEnd, code } of lines) {
    let inert = literal || /^\s*</.test(text.slice(quoteEnd));

    const parts: InkPlacementLine["parts"] = [];
    const protectedRanges: InkRange[] = [...code];
    let cursor = offset;
    while (references[index] && references[index]!.from < end) {
      const ink = references[index++]!;
      if (ink.from < offset || ink.to > end) continue;
      if (cursor < ink.from) parts.push({ from: cursor, to: ink.from, text: source.slice(cursor, ink.from) });
      parts.push({ from: ink.from, to: ink.to, text: ink.anchor ?? ink.title, ink });
      protectedRanges.push(ink);
      cursor = ink.to;
    }
    if (cursor < end || !parts.length) parts.push({ from: cursor, to: end, text: source.slice(cursor, end) });
    const prosePrefix = /^(?: {0,3}(?:#{1,6}[ \t]+|[-+*][ \t]+(?:\[[ xX]\][ \t]+)?|\d{1,9}[.)][ \t]+))/.exec(text.slice(quoteEnd));
    const prefixEnd = quoteEnd + (prosePrefix?.[0].length ?? 0);
    if (prefixEnd) protectedRanges.push({ from: offset - 1, to: offset + prefixEnd });

    // Protect inline destinations through the actual matching parenthesis.
    // A destination that cannot be delimited safely makes the line inert.
    const constructs = /!?(?:\[[^\[\]]*\]\(|\[[^\[\]]*\]\[[^\[\]]*\])|<[^<>]*>|\\./gu;
    let complete = 0;
    for (const token of text.matchAll(constructs)) {
      const from = offset + token.index;
      if (token.index < complete || code.some(span => span.from <= from && from < span.to)
        || protectedRanges.some(span => span.from === from && span.to > from)) continue;
      complete = token.index + token[0].length;
      if (token[0].startsWith("[") || token[0].startsWith("![")) {
        if (token[0].endsWith("(")) {
          complete = destinationEnd(text, complete);
          if (!complete) { inert = true; break; }
        }
      }
      protectedRanges.push({ from, to: offset + complete });
    }
    const unmatched = Array.from(text.matchAll(/[\[\]`]/g)).some(mark => {
      const position = offset + mark.index;
      return !protectedRanges.some(span => span.from <= position && position < span.to);
    });
    inert ||= unmatched;
    rows.push({ from: offset, to: end, text, inert, parts, protected: protectedRanges });
  }
  return rows;
}

const graphemes = typeof Intl.Segmenter === "function" ? new Intl.Segmenter(undefined, { granularity: "grapheme" }) : undefined;

export function inkTextBoundary(source: string, offset: number, forward: boolean) {
  if (offset <= 0 || offset >= source.length) return offset;
  const grapheme = graphemes?.segment(source).containing(offset);
  if (grapheme && grapheme.index < offset) return forward ? grapheme.index + grapheme.segment.length : grapheme.index;
  if (splitsSurrogate(source, offset)) return offset + (forward ? 1 : -1);
  return offset;
}

export function placementProblem(source: string, rows: readonly InkPlacementLine[], range: InkRange) {
  const { from, to } = range;
  if (!Number.isSafeInteger(from) || !Number.isSafeInteger(to) || from < 0 || to > source.length ||
      from > to || inkTextBoundary(source, from, true) !== from || inkTextBoundary(source, to, true) !== to) return "Choose a valid text boundary.";
  const row = rows.find(line => line.from <= from && from <= line.to);
  if (!row || row.to < to) return "Choose words on the same Markdown line, or place ink between paragraphs.";
  if (row.inert || row.protected.some(item => overlap(range, item))) return "Choose plain text outside Markdown syntax or an existing attachment.";
  if (from !== to && (!validInkAnchor(source.slice(from, to)) || source[from - 1] === "!")) {
    return "Choose plain words without formatting marks, or place ink beside them.";
  }
}

const words = typeof Intl.Segmenter === "function" ? new Intl.Segmenter(undefined, { granularity: "word" }) : undefined;
export function placementWords(line: InkPlacementLine): InkRange[] {
  if (words) {
    return Array.from(words.segment(line.text)).flatMap(({ index, segment, isWordLike }) =>
      isWordLike ? [{ from: line.from + index, to: line.from + index + segment.length }] : []);
  }
  return Array.from(line.text.matchAll(/[\p{L}\p{N}\p{M}]+(?:['’][\p{L}\p{N}\p{M}]+)*/gu), word =>
    ({ from: line.from + word.index, to: line.from + word.index + word[0].length }));
}
