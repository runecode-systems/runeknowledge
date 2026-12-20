interface PathEntry {
  path: string;
  name: string;
}

interface PathGroup {
  parent: string;
  notes: PathEntry[];
}

const maxDecoratedMatches = 256;

// Odd-indexed parts are literal matches. Keep the remaining text in one part
// so a repeated phrase cannot create an unbounded number of nodes.
export function splitLiteral(text: string, phrase?: string): string[] {
  if (!phrase) return [text];
  const lowercase = Array.from(phrase, scalar => scalar.toLowerCase());
  const parts: string[] = [];
  let start = 0;
  let previousEnd = 0;
  for (const scalar of text) {
    if (start >= previousEnd) {
      const end = lowercaseMatchEnd(text, start, lowercase);
      if (end !== undefined) {
        parts.push(text.slice(previousEnd, start), text.slice(start, end));
        previousEnd = end;
        if (parts.length === maxDecoratedMatches * 2) break;
      }
    }
    start += scalar.length;
  }
  parts.push(text.slice(previousEnd));
  return parts;
}

function lowercaseMatchEnd(text: string, start: number, lowercase: readonly string[]): number | undefined {
  let end = start;
  for (const expected of lowercase) {
    const point = text.codePointAt(end);
    if (point === undefined) return;
    const scalar = String.fromCodePoint(point);
    if (scalar.toLowerCase() !== expected) return;
    end += scalar.length;
  }
  return end;
}

export function pathGroups(paths: readonly string[]): PathGroup[] {
  const groups: PathGroup[] = [];
  for (const path of paths) {
    const slash = path.lastIndexOf("/");
    const parent = slash < 0 ? "" : path.slice(0, slash);
    const entry = { path, name: path.slice(slash + 1) };
    const previous = groups.at(-1);
    // Preserve the engine's order even when the same parent appears in later runs.
    if (previous?.parent === parent) previous.notes.push(entry);
    else groups.push({ parent, notes: [entry] });
  }
  return groups;
}

export type FolderNavigation =
  | { kind: "folder"; path: string | null }
  | { kind: "containing-folder" }
  | { kind: "up" };

interface Folder {
  parent: string;
  children: PathEntry[];
  notes: PathEntry[];
}

export function notebookFolders(paths: readonly string[]): Map<string, Folder> {
  const root: Folder = { parent: "", children: [], notes: [] };
  const folders = new Map([["", root]]);
  for (const path of paths) {
    const components = path.split("/");
    const name = components.pop() ?? "";
    let parent = "";
    let folder = root;
    for (const component of components) {
      const childPath = parent ? `${parent}/${component}` : component;
      let child = folders.get(childPath);
      if (!child) {
        child = { parent, children: [], notes: [] };
        folders.set(childPath, child);
        folder.children.push({ path: childPath, name: component });
      }
      parent = childPath;
      folder = child;
    }
    folder.notes.push({ path, name });
  }
  return folders;
}

type Block =
  | { kind: "heading"; level: number; text: string }
  | { kind: "paragraph"; text: string; strong?: string[] }
  | { kind: "quote" | "code"; text: string }
  | { kind: "unordered"; items: string[] }
  | { kind: "ordered"; start: number; items: string[] };

export type Preview =
  | { kind: "empty" | "literal" | "limit" }
  | { kind: "blocks"; blocks: Block[] };

const maxBytes = 256 * 1024;
const maxLines = 4_000;
const maxBlocks = 2_000;
const blank = /^[ \t]*$/;
const fence = /^( {0,3})(`{3,}(?!`)|~{3,}(?!~))(.*)$/;
// previewMarkdown splits CR and LF, so Unicode separators belong to the heading text.
const heading = /^(#{1,6})[ \t]+(.*)$/s;
const quote = /^>[ \t]?/;
const unordered = /^[-+*][ \t]+/;
const ordered = /^(\d{1,9})\.[ \t]+/;

function headingText(text: string): string {
  let end = text.length;
  while (text[end - 1] === " " || text[end - 1] === "\t") end--;
  let start = end;
  while (text[start - 1] === "#") start--;
  if (start === end) return text;
  if (start === 0) return "";
  let separator = start;
  while (text[separator - 1] === " " || text[separator - 1] === "\t") separator--;
  return separator === start ? text : text.slice(0, separator);
}

// Only recognize isolated, same-line pairs in otherwise plain paragraphs.
type InlineMask = (text: string) => readonly { from: number; to: number }[];

function paragraphStrong(text: string, remaining: number, opaque?: InlineMask): string[] | undefined {
  if (!remaining || !text.includes("**")) return;
  let start = 0;
  let masked = "";
  for (const { from, to } of opaque?.(text) ?? []) {
    // Keep attachment markup opaque, but preserve its offsets and the
    // punctuation boundary immediately outside the link.
    masked += text.slice(start, from) + ".".repeat(to - from);
    start = to;
  }
  masked += text.slice(start);
  if (/[\\`_~<>\[\]]|:\/\//.test(masked)) return;
  const parts = masked.split("**", 2 * remaining + 2);
  if (parts.length % 2 === 0 || parts.length > 2 * remaining + 1 || parts.length === 1) return;
  for (const [index, part] of parts.entries()) {
    if (part.includes("*")) return;
    if (index % 2) {
      if (!/^\S(?:[^\r\n]*\S)?$/.test(part)) return;
    } else {
      // Restrict the text outside a pair to unambiguous delimiter boundaries.
      if (index && part && !/^[\s\p{P}]/u.test(part)) return;
      if (index < parts.length - 1 && part && !/[\s\p{P}]$/u.test(part)) return;
    }
  }
  // Empty text between pairs would make a four-asterisk run.
  if (parts.slice(1, -1).some(part => !part)) return;
  start = 0;
  return parts.map(part => {
    const original = text.slice(start, start + part.length);
    start += part.length + 2;
    return original;
  });
}

export function previewMarkdown(source: string, opaque?: InlineMask): Preview {
  // The byte limit bounds parsing and the line limit also bounds list item nodes.
  if (source.length > maxBytes || new TextEncoder().encode(source).length > maxBytes) {
    return { kind: "limit" };
  }

  const input = source.replace(/^\uFEFF/, "");
  const lines = input.split(/(\r\n|\r|\n)/);
  if (lines.length > maxLines * 2 - 1) return { kind: "limit" };
  const blocks: Block[] = [];
  const line = (index: number) => lines[index] ?? "";
  let index = 0;
  let strongBudget = 256;

  const frontmatter = /^(---|\+\+\+)[ \t]*$/.exec(line(0))?.[1];
  if (frontmatter) {
    index = 2;
    while (index < lines.length && line(index).trimEnd() !== frontmatter) index += 2;
    if (index >= lines.length) return { kind: "literal" };
    blocks.push({ kind: "paragraph", text: lines.slice(0, index + 1).join("") });
    index += 2;
  }

  while (index < lines.length) {
    const text = line(index);
    if (blank.test(text)) {
      index += 2;
      continue;
    }
    if (blocks.length >= maxBlocks) return { kind: "limit" };

    const opening = fence.exec(text);
    const marker = opening?.[2];
    const title = heading.exec(text);
    const number = ordered.exec(text);
    if (opening && marker) {
      // Indented fences require removing indentation from their content.
      if (opening[1] || (marker.startsWith("`") && opening[3]?.includes("`"))) return { kind: "literal" };
      index += 2;
      const start = index;
      const closing = new RegExp(`^ {0,3}${marker[0]}{${marker.length},}[ \t]*$`);
      while (index < lines.length && !closing.test(line(index))) index += 2;
      if (index >= lines.length) return { kind: "literal" };
      blocks.push({ kind: "code", text: lines.slice(start, index).join("") });
    } else if (title?.[1] && title[2] !== undefined) {
      blocks.push({
        kind: "heading",
        level: title[1].length,
        text: headingText(title[2]),
      });
    } else if (quote.test(text)) {
      const parts: string[] = [];
      while (quote.test(line(index))) {
        parts.push(line(index).replace(quote, ""));
        index += 2;
      }
      blocks.push({ kind: "quote", text: parts.join("\n") });
      continue;
    } else if (number || unordered.test(text)) {
      const pattern = number ? ordered : unordered;
      const items: string[] = [];
      while (pattern.test(line(index))) {
        items.push(line(index).replace(pattern, ""));
        index += 2;
      }
      if (/^[ \t]+\S/.test(line(index))) return { kind: "literal" };
      blocks.push(number
        ? { kind: "ordered", start: Number(number[1]), items }
        : { kind: "unordered", items });
      continue;
    } else {
      const start = index;
      do {
        // A block tag or indentation can change how later lines are interpreted.
        if (/^(?:[ \t]*<| {4}|\t)/.test(line(index))) return { kind: "literal" };
        index += 2;
      } while (!blank.test(line(index)) && !fence.test(line(index)) && !heading.test(line(index))
        && !quote.test(line(index)) && !ordered.test(line(index)) && !unordered.test(line(index)));
      const paragraph = lines.slice(start, index - 1).join("");
      const strong = paragraphStrong(paragraph, strongBudget, opaque);
      if (strong) strongBudget -= (strong.length - 1) / 2;
      blocks.push(strong ? { kind: "paragraph", text: paragraph, strong } : { kind: "paragraph", text: paragraph });
      continue;
    }
    index += 2;
  }

  return blocks.length ? { kind: "blocks", blocks } : { kind: "empty" };
}
