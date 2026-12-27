import type { EditorSelection } from "./markdown-edit";

export interface SketchTarget {
  session: string;
  path: string;
  revision: string;
}

export type SketchNotice = { path: string } & ({ reference: string } | { message: string });

export interface InkReference {
  from: number;
  to: number;
  asset: string;
  title: string;
  anchor?: string;
}

const assetName = "rkn-sketch-[0-9a-f]{32}\\.svg";
const assetPattern = new RegExp(`^${assetName}$`, "u");
const inkTitle = /^[^\[\]\\\x00-\x1f\x7f]{1,120}$/u;

export function isSketchAsset(value: unknown): value is string {
  return typeof value === "string" && value.length === 47 && assetPattern.test(value);
}

export function validInkTitle(title: string) {
  return title.length <= 120 && !!title.trim() && inkTitle.test(title);
}

export function validInkAnchor(text: string) {
  return text.length <= 320 && text === text.trim() && !!text &&
    !/[\[\]\\`*_~<>\x00-\x1f\x7f]/u.test(text);
}

export function sketchReference(asset: string, title = "Ink", anchor?: string) {
  const label = title.trim();
  if (anchor !== undefined) {
    const portable = label.replaceAll("&", "&amp;").replaceAll('"', "&quot;");
    return `[${anchor}](${asset} "${portable}")`;
  }
  return `![${label}](${asset})`;
}

function escaped(text: string, from: number) {
  let prefix = from;
  while (prefix > 0 && text[prefix - 1] === "\\") prefix--;
  return (from - prefix) % 2 !== 0;
}

// CommonMark code spans close only on a backtick run of the same length.
export function inlineCodeRanges(row: string) {
  const runs = Array.from(row.matchAll(/`+/g));
  const next = new Map<number, number>();
  const closes: (number | undefined)[] = [];
  for (let i = runs.length - 1; i >= 0; i--) {
    const size = runs[i]![0].length;
    closes[i] = next.get(size);
    next.set(size, i);
  }
  const ranges: { from: number; to: number }[] = [];
  for (let i = 0; i < runs.length; i++) {
    const end = closes[i];
    if (end !== undefined && !escaped(row, runs[i]!.index)) {
      ranges.push({ from: runs[i]!.index, to: runs[end]!.index + runs[end]![0].length });
      i = end;
    }
  }
  return ranges;
}

// Strip blockquote container prefixes before detecting fences; offsets still
// refer to the original source. Deeper quote markers inside a fence are literal.
function markdownLiteralLines() {
  let fence: { delimiter: string; depth: number; listIndent: number } | undefined;
  let frontmatter: string | undefined;
  return (row: string, first: boolean) => {
    const opener = first ? /^(?:\uFEFF)?(---|\+\+\+)[ \t]*$/.exec(row)?.[1] : undefined;
    if (opener) { frontmatter = opener; return { literal: true, quoteEnd: 0 }; }
    if (frontmatter) {
      if (row.trimEnd() === frontmatter) frontmatter = undefined;
      return { literal: true, quoteEnd: 0 };
    }
    const quote = /(?: {0,3}>[ \t]?)/gy;
    let depth = 0, quoteEnd = first && row.startsWith("\uFEFF") ? 1 : 0;
    quote.lastIndex = quoteEnd;
    while (quote.exec(row)) { depth++; quoteEnd = quote.lastIndex; }
    const body = row.slice(quoteEnd);
    const indentation = /^ */.exec(body)![0].length;
    if (fence && (depth < fence.depth ||
      (depth === fence.depth && indentation < fence.listIndent && body.trim()))) fence = undefined;
    if (fence) {
      const marker = /^(`{3,}|~{3,})[ \t]*$/.exec(body.trimStart())?.[1];
      if (depth === fence.depth && indentation <= fence.listIndent + 3 && marker &&
        marker[0] === fence.delimiter[0] && marker.length >= fence.delimiter.length) fence = undefined;
      return { literal: true, quoteEnd };
    }
    const listIndent = /^ {0,3}(?:[-+*]|\d{1,9}[.)])[ \t]+/.exec(body)?.[0].length ?? 0;
    const marker = /^ {0,3}(`{3,}|~{3,})/.exec(body.slice(listIndent))?.[1];
    if (marker) fence = { delimiter: marker, depth, listIndent };
    return { literal: !!marker || /^(?: {4}|\t)/.test(body), quoteEnd };
  };
}

// Pair backticks across nonblank lines of the same prose run, not across a
// blank line, frontmatter, or a fenced block. Keep offsets in the unmodified source.
export function markdownInkLines(source: string) {
  const classify = markdownLiteralLines();
  const rows = [];
  let offset = 0;
  let paragraphStart = 0;
  const lines = source.split(/(\r\n|\r|\n)/u);
  for (let i = 0; i < lines.length; i += 2) {
    const text = lines[i]!;
    const state = classify(text, i === 0);
    const from = offset;
    const to = from + text.length;
    rows.push({ from, to, text, ...state, code: [] as ReturnType<typeof inlineCodeRanges> });
    offset = to + (lines[i + 1]?.length ?? 0);
    if (!state.literal && text.slice(state.quoteEnd).trim() && i + 2 < lines.length) continue;
    const limit = state.literal ? rows.length - 1 : rows.length;
    if (paragraphStart < limit) {
      const start = rows[paragraphStart]!.from;
      const end = rows[limit - 1]!.to;
      const ranges = inlineCodeRanges(source.slice(start, end));
      let next = 0;
      for (let j = paragraphStart; j < limit; j++) {
        const row = rows[j]!;
        while (ranges[next] && start + ranges[next]!.to <= row.from) next++;
        for (let k = next; ranges[k] && start + ranges[k]!.from < row.to; k++) {
          row.code.push({ from: start + ranges[k]!.from, to: start + ranges[k]!.to });
        }
      }
    }
    paragraphStart = rows.length;
  }
  return rows;
}

export function inkReferences(text: string, lines?: ReturnType<typeof markdownInkLines>): InkReference[] {
  if (!text.includes("](rkn-sketch-")) return [];
  const pattern = new RegExp(`!\\[([^\\[\\]\\\\\\x00-\\x1f\\x7f]{1,120})\\]\\((${assetName})\\)`, "gu");
  const attach = new RegExp(`\\[([^\\[\\]\\\\\\x60*_~<>\\x00-\\x1f\\x7f]{1,320})\\]\\((${assetName}) "([^"\\x00-\\x1f\\x7f]{1,720})"\\)`, "gu");
  const result: InkReference[] = [];
  // Avoid presenting examples as clickable attachments. The raw note remains intact.
  for (const { from: offset, text: row, literal, code } of lines ?? markdownInkLines(text)) {
    if (!literal && row.includes("](rkn-sketch-")) {
      const tokens: { match: RegExpExecArray; title: string; anchor?: string }[] = [
        ...Array.from(row.matchAll(pattern), match => ({ match, title: match[1]! })),
        ...Array.from(row.matchAll(attach), match => ({
          match, anchor: match[1]!, title: match[3]!.replace(/&(?:amp|quot);/g, entity => entity === "&amp;" ? "&" : '"'),
        })),
      ].sort((a, b) => a.match.index - b.match.index);
      let codeIndex = 0;
      let lastEnd = 0;
      for (const { match, title, anchor } of tokens) {
        const from = offset + match.index;
        while (code[codeIndex] && from >= code[codeIndex]!.to) codeIndex++;
        const within = code[codeIndex];
        if (match.index < lastEnd || escaped(row, match.index) || (within && from >= within.from)
          || (anchor !== undefined && (row[match.index - 1] === "!" || !validInkAnchor(anchor)))
          || !validInkTitle(title)) continue;
        lastEnd = match.index + match[0].length;
        result.push({ from, to: offset + lastEnd, asset: match[2]!, title: title.trim() === "Sketch" ? "Ink" : title.trim(), anchor });
        if (result.length === 256) return result;
      }
    }
  }
  return result;
}

export function sketchAt(text: string, { start, end }: EditorSelection) {
  return inkReferences(text).find(({ from, to }) => start === end ? from <= start && start < to : start === from && end === to);
}
