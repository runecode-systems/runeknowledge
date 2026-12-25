import type { SketchTarget } from "./sketch-reference";

export interface EditorSelection {
  start: number;
  end: number;
  direction: "forward" | "backward" | "none";
  scroll: number;
}

export interface EditorState {
  text: string;
  selection: EditorSelection;
}

export const markdownCommands = [
  { id: 1, label: "Heading 1", key: "Digit1", shortcut: "1" },
  { id: 2, label: "Heading 2", key: "Digit2", shortcut: "2" },
  { id: 3, label: "Heading 3", key: "Digit3", shortcut: "3" },
  { id: 4, label: "Heading 4", key: "Digit4", shortcut: "4" },
  { id: 5, label: "Heading 5", key: "Digit5", shortcut: "5" },
  { id: 6, label: "Heading 6", key: "Digit6", shortcut: "6" },
  { id: "bold", label: "Bold", key: "KeyB", shortcut: "B" },
  { id: "bullet", label: "Bullet list", key: "Digit8", shortcut: "8", shift: true },
  { id: "numbered", label: "Numbered list", key: "Digit7", shortcut: "7", shift: true },
  { id: "checklist", label: "Checklist", key: "Digit9", shortcut: "9", shift: true },
  { id: "link", label: "Link", key: "KeyK", shortcut: "K" },
  { id: "code", label: "Fenced code", key: "KeyC", shortcut: "C", shift: true },
] as const satisfies readonly { id: string | number; label: string; key: string; shortcut: string; shift?: boolean }[];

export type MarkdownCommand = (typeof markdownCommands)[number]["id"];

export function splitsSurrogate(text: string, offset: number) {
  const left = text.charCodeAt(offset - 1);
  const right = text.charCodeAt(offset);
  return left >= 0xd800 && left <= 0xdbff && right >= 0xdc00 && right <= 0xdfff;
}

function selectedStrong(text: string, start: number, end: number) {
  if (start === end) return;
  const lineStart = start ? text.lastIndexOf("\n", start - 1) + 1 : 0;
  const newline = text.indexOf("\n", end);
  const line = text.slice(lineStart, newline < 0 ? text.length : newline);
  // Do not remove delimiter text within code spans or across competing runs.
  if (line.includes("`")) return;
  for (const match of line.matchAll(/(^|[^\\*])(\*\*(?!\*)([^\s*](?:[^*\r\n]*?[^\s*])?)\*\*(?!\*))/g)) {
    const from = lineStart + match.index + match[1]!.length;
    const to = from + match[2]!.length;
    const body = match[3]!;
    if (body.endsWith("\\")) continue;
    if ((start === from && end === to) || (start === from + 2 && end === to - 2)) {
      return { from, to, body };
    }
  }
}

export function applyCommand(command: MarkdownCommand, state: EditorState): EditorState {
  const { text, selection } = state;
  const { start, end } = selection;
  if (!Number.isInteger(start) || !Number.isInteger(end) || start < 0 || end < start || end > text.length
    || splitsSurrogate(text, start) || splitsSurrogate(text, end)) return state;

  function replace(from: number, to: number, value: string, head: number, tail = head): EditorState {
    return {
      text: text.slice(0, from) + value + text.slice(to),
      selection: { ...selection, start: head, end: tail, direction: head === tail ? "none" : selection.direction },
    };
  }

  const selected = text.slice(start, end);
  if (command === "bold") {
    const strong = selectedStrong(text, start, end);
    if (strong) return replace(strong.from, strong.to, strong.body, strong.from, strong.to - 4);
    return replace(start, end, `**${selected}**`, start + 2, end + 2);
  }
  if (command === "link") {
    const label = selected.replace(/[\\[\]]/g, "\\$&");
    return replace(start, end, `[${label}]()`, selected ? start + label.length + 3 : start + 1);
  }

  const from = start === 0 ? 0 : text.lastIndexOf("\n", start - 1) + 1;
  const endsAtNextLine = start < end && text[end - 1] === "\n";
  const newline = text.indexOf("\n", endsAtNextLine ? end - 1 : end);
  const to = newline === -1 ? text.length : newline;
  const block = text.slice(from, to);
  if (command === "code") {
    let width = 3;
    for (const run of block.matchAll(/`+/g)) width = Math.max(width, run[0].length + 1);
    const fence = "`".repeat(width);
    const offset = width + 1;
    return replace(from, to, `${fence}\n${block}\n${fence}`, start + offset,
      (endsAtNextLine ? to + 1 : end) + offset);
  }

  let sourceOffset = from;
  let mappedStart = start;
  let mappedEnd = end;
  let number = 0;
  const lines = block.split("\n");
  const replacement = lines.map(line => {
    const indent = /^[ \t]*/.exec(line)![0];
    const body = line.slice(indent.length);
    let oldPrefix = "";
    let prefix = "";
    if (body || lines.length === 1) {
      if (typeof command === "number") {
        const heading = /^(#{1,6})([ \t]+|$)/.exec(body);
        oldPrefix = heading?.[0] ?? "";
        prefix = heading?.[1]?.length === command ? "" : "#".repeat(command) + " ";
      } else {
        const list = /^(?:[-+*]|\d{1,9}[.)])(?:[ \t]+|$)(?:(\[[ xX]\])(?:[ \t]+|$))?/.exec(body);
        oldPrefix = list?.[0] ?? "";
        if (command === "checklist") prefix = `- ${list?.[1] ?? "[ ]"} `;
        if (command === "bullet") prefix = "- ";
        if (command === "numbered") prefix = `${++number}. `;
      }
    }
    const position = sourceOffset + indent.length;
    const delta = prefix.length - oldPrefix.length;
    function shift(offset: number) {
      if (offset < position) return 0;
      if (offset < position + oldPrefix.length) return position + prefix.length - offset;
      return delta;
    }
    mappedStart += shift(start);
    mappedEnd += shift(end);
    sourceOffset += line.length + 1;
    return indent + prefix + body.slice(oldPrefix.length);
  }).join("\n");

  return replace(from, to, replacement, mappedStart, mappedEnd);
}

export interface TextTransaction {
  start: number;
  removed: string;
  inserted: string;
  before: EditorSelection;
  after: EditorSelection;
}

export function transaction(before: EditorState, after: EditorState): TextTransaction | null {
  if (before.text === after.text) return null;
  let start = 0;
  let left = before.text.length;
  let right = after.text.length;
  while (start < left && start < right && before.text[start] === after.text[start]) start++;
  if (splitsSurrogate(before.text, start) || splitsSurrogate(after.text, start)) start--;
  while (left > start && right > start && before.text[left - 1] === after.text[right - 1]) {
    left--;
    right--;
  }
  if (splitsSurrogate(before.text, left) || splitsSurrogate(after.text, right)) {
    left++;
    right++;
  }
  return {
    start, removed: before.text.slice(start, left), inserted: after.text.slice(start, right),
    before: before.selection, after: after.selection,
  };
}

export function appendTransaction(stack: TextTransaction[], edit: TextTransaction) {
  const next = [...stack.slice(-99), edit];
  let units = 0;
  for (let i = next.length - 1; i >= 0; i--) {
    const { removed, inserted } = next[i]!;
    units += removed.length + inserted.length;
    if (units > 2 * 1024 * 1024) return next.slice(Math.min(i + 1, next.length - 1));
  }
  return next;
}

export function replay(text: string, edit: TextTransaction, redo: boolean): EditorState {
  const { start, removed, inserted, before, after } = edit;
  const oldText = redo ? removed : inserted;
  return {
    text: text.slice(0, start) + (redo ? inserted : removed) + text.slice(start + oldText.length),
    selection: redo ? after : before,
  };
}

export interface EditorBinding {
  readonly sketchTarget: SketchTarget | undefined;
  key: symbol;
  current(): boolean;
  writable(): boolean;
  get text(): string;
  get composing(): boolean;
  get discardUnconfirmed(): boolean;
  get publicationPaused(): boolean;
  get abandonBlocked(): boolean;
  history: { undo: TextTransaction[]; redo: TextTransaction[] };
  update(state: EditorState): void;
  compose(value: boolean, committed?: string | null): void;
  save(): Promise<void>;
  recover(): Promise<void>;
  discard(): void;
  abandon(): void;
}
