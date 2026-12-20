import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { nextTick } from "vue";
import { inkReferences } from "../src/sketch-reference.ts";
import { editInput, editableNote, editorKey, linuxKeys, mount, rendererModule, splitChoice } from "./renderer-harness.mjs";

const { inkPlacementLines, inkTextBoundary, placementProblem, placementWords } = await import(rendererModule("./ink-placement"));

const asset = "rkn-sketch-" + "b".repeat(32) + ".svg";

function take(ui, command) {
  const value = ui.calls.shift();
  assert.equal(value?.command, command);
  return value;
}

async function choose(ui, viaKeyboard, field) {
  if (viaKeyboard) assert.ok(editorKey(field, "l", "KeyL", { ...linuxKeys, shiftKey: true }));
  else {
    const button = ui.button("Insert");
    button.props.onClick({ currentTarget: button, clientX: 390, clientY: 210, detail: 1 });
  }
  await nextTick();
  assert.equal(ui.focused, ui.button("Ink"));
  ui.button("Ink").props.onClick();
  await nextTick();
  await nextTick();
  const surface = ui.nodes().find(node => node.props["aria-label"] === "Place ink in Markdown");
  assert.equal(ui.focused, surface);
  return surface;
}

function key(surface, key, extra = {}) {
  surface.props.onKeydown({ key, target: surface, preventDefault() {}, stopPropagation() {}, ...extra });
  return new Promise(setImmediate);
}

function pointerDriver(surface, pos) {
  const row = surface.children.find(node => node.props["data-ink-line"] === pos);
  const span = row.children.find(node => "data-ink-text" in node.props);
  const text = { nodeType: 3, parentElement: span };
  Object.defineProperty(span, "firstChild", { value: text });
  const document = surface.ownerDocument;
  span.closest = selector => selector === "[data-ink-line]" ? row : null;
  span.hasAttribute = name => name in span.props;
  const width = 10;
  const left = 100;
  const top = 215;
  const box = (from, to) => ({ left: left + from * width, right: left + to * width, top,
    bottom: top + 20, width: (to - from) * width, height: 20 });
  document.createRange = () => {
    let from = 0, to = 0;
    return {
      setStart(_, at) { from = at; },
      setEnd(_, at) { to = at; },
      getBoundingClientRect() { return box(from, to); },
      getClientRects() { return [box(from, to)]; },
    };
  };
  document.elementFromPoint = () => span;
  document.caretPositionFromPoint = x => ({ offsetNode: text, offset: Math.min(span.text.length, Math.round((x - left) / width)) });
  return (phase, place) => surface.props["onPointer" + phase]({
    target: span, currentTarget: surface, pointerId: 1, button: 0,
    clientX: left + place * width, clientY: top + 4, preventDefault() {},
  });
}

async function publish(ui) {
  ui.button("Add to note").props.onClick();
  take(ui, "publish_sketch").resolve({ asset });
  await new Promise(setImmediate);
}

test("placement targets valid Unicode words, blank lines and line ends but rejects nesting, UTF-16 and hard line splits", () => {
  const source = "one one café 𐐀\n\n**bold** [site](https://a.example)";
  const lines = inkPlacementLines(source);
  assert.deepEqual(placementWords(lines[0]), [{ from: 0, to: 3 }, { from: 4, to: 7 }, { from: 8, to: 12 }, { from: 13, to: 15 }]);
  for (const p of [{ from: 4, to: 7 }, { from: 8, to: 15 }, { from: 15, to: 15 }, { from: 16, to: 16 }]) {
    assert.equal(placementProblem(source, lines, p), undefined);
  }
  for (const p of [{ from: 14, to: 14 }, { from: 8, to: 19 }, { from: 17, to: 25 }, { from: 28, to: 29 }]) {
    assert.ok(placementProblem(source, lines, p), JSON.stringify(p));
  }
  const combined = "é e\u0301 𐐀";
  assert.equal(inkTextBoundary(combined, 3, true), 4);
  assert.equal(inkTextBoundary(combined, 3, false), 2);
  assert.ok(placementProblem(combined, inkPlacementLines(combined), { from: 3, to: 3 }));
  const code = "```md\ninside\n```";
  assert.ok(placementProblem(code, inkPlacementLines(code), { from: 6, to: 12 }));
});

test("fixed-height placement feedback cannot reflow the source when hover text grows", () => {
  const sfc = readFileSync(new URL("../src/InkPlacementSurface.vue", import.meta.url), "utf8");
  const style = /\.ink-placement-notice\s*\{([^}]+)\}/.exec(sfc)?.[1];
  assert.ok(style);
  assert.match(style, /block-size:\s*[\d.]+rem/);
  assert.match(style, /white-space:\s*nowrap/);
  assert.match(style, /overflow:\s*hidden/);
  assert.match(sfc, /role="status" :title="announce"/);
});

test("code delimiters and quoted fences reject placement and are not treated as Ink links", () => {
  const link = '[hidden](' + asset + ' "Ink")';
  for (const source of [
    "before ``outside ` inside after`` then",
    "before ```inside `` ticks``` then",
    "> ```md\n> inside\n> ```\n> then",
    "  > > ~~~~md\r\n >   > inside\r\n  >> ~~~~\r\n>> then",
  ]) {
    const from = source.indexOf("inside");
    const to = from + "inside".length;
    const rows = inkPlacementLines(source);
    assert.ok(placementProblem(source, rows, { from, to }), source);
    assert.ok(placementProblem(source, rows, { from: from + 1, to: from + 1 }), source);
    const after = source.lastIndexOf("then");
    assert.equal(placementProblem(source, rows, { from: after, to: after + 4 }), undefined, source);
    const replaced = source.replace("inside", link);
    assert.deepEqual(inkReferences(replaced), [], source);
    assert.equal(inkReferences(replaced.replace("then", link)).length, 1, source);
  }
});

test("multiline backticks and quoted list fences protect code without swallowing adjacent prose", () => {
  const link = '[marker](' + asset + ' "Ink")';
  for (const source of [
    "before ``one\ninside\ntwo`` after",
    "before ``one\r\ninside\r\ntwo`` after",
    "> - ```md\n>   inside\n>   ```\n> after",
    ">> 12. ~~~~md\n>>     inside\n>>     ~~~~\n>> after",
  ]) {
    const from = source.indexOf("inside");
    const rows = inkPlacementLines(source);
    assert.ok(placementProblem(source, rows, { from: from + 2, to: from + 2 }), source);
    assert.ok(placementProblem(source, rows, { from, to: from + 6 }), source);
    const after = source.lastIndexOf("after");
    assert.equal(placementProblem(source, rows, { from: after, to: after + 5 }), undefined, source);
    assert.deepEqual(inkReferences(source.replace("inside", link).replace("after", link)).map(ref => ref.from),
      [after + link.length - "inside".length], source);
  }
  for (const source of [
    "unmatched ``\n\n" + link,
    "unmatched ``\nmismatched `\n" + link,
  ]) {
    assert.equal(inkReferences(source).length, 1, source);
  }
});

test("balanced or escaped destinations are protected; ambiguous malformed links are refused", () => {
  for (const source of [
    "[see](https://example.org/a(b)/inside) after",
    "[see](https://example.org/a\\)/inside) after",
    '[see](target "title) inside") after',
    "[see](<https://example.org/a)/inside>) after",
  ]) {
    const rows = inkPlacementLines(source);
    const from = source.indexOf("inside");
    const after = source.lastIndexOf("after");
    assert.ok(placementProblem(source, rows, { from: from + 1, to: from + 1 }), source);
    assert.ok(placementProblem(source, rows, { from, to: from + 6 }), source);
    assert.equal(placementProblem(source, rows, { from: after, to: after + 5 }), undefined, source);
  }
  const malformed = "[see](https://example.org/a(b)/inside";
  assert.ok(placementProblem(malformed, inkPlacementLines(malformed), { from: malformed.length, to: malformed.length }));
});

test("direct Add Ink refuses a literal caret without changing or publishing source", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const original = "before ``one\ninside\ntwo`` after";
  const field = await editableNote(ui, original);
  const offset = original.indexOf("inside") + 2;
  field.setSelectionRange(offset, offset);
  await ui.button("Add Ink").props.onClick();
  assert.equal(field.value, original);
  assert.equal(field.selectionStart, offset);
  assert.equal(ui.calls.length, 0);
  assert.ok(ui.nodes().some(node => node.props.role === "status" && /Choose plain text outside/.test(node.text)));
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Ink drawing surface"));
  field.setSelectionRange(original.length, original.length);
  await ui.button("Add Ink").props.onClick();
  await publish(ui);
  assert.equal(field.value, original + "![Ink](" + asset + ")");
});

test("pointer wheel clamps around a button press and attaches to the exact second duplicate word", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const original = "echo echo café";
  const field = await editableNote(ui, original);
  await ui.resize(460);
  const surface = await choose(ui);
  const pointer = pointerDriver(surface, 0);
  pointer("move", 6.35);
  await nextTick();
  const indication = ui.nodes().find(node => node.props.role === "status" && node.text.startsWith("Attach ink"));
  assert.equal(indication.text, "Attach ink to “echo”.");
  pointer("down", 6.35);
  pointer("up", 6.35);
  await new Promise(setImmediate);
  assert.equal(field.value, original);
  await publish(ui);
  assert.equal(field.value, `echo [echo](${asset} "Ink") café`);
  const refs = inkReferences(field.value);
  assert.equal(refs[0]?.from, 5);
  assert.equal(refs[0]?.anchor, "echo");
  assert.equal(ui.nodes().filter(node => node.props["aria-label"] === "Text with ink: echo").length, 2);
  const raw = ui.button("Raw Markdown");
  await raw.props.onClick();
  assert.ok(editorKey(field, "z", "KeyZ"));
  assert.equal(field.value, original);
  assert.ok(editorKey(field, "z", "KeyZ", { shiftKey: true }));
  assert.equal(field.value, `echo [echo](${asset} "Ink") café`);
});

test("a pointer press to the right of a line places point ink, not an attachment to the final word", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const original = "Line ends\nNext line";
  const field = await editableNote(ui, original);
  const surface = await choose(ui);
  const pointer = pointerDriver(surface, 0);
  pointer("down", 12);
  pointer("up", 12);
  await new Promise(setImmediate);
  await publish(ui);
  assert.equal(field.value, `Line ends![Ink](${asset})\nNext line`);
});

test("dragging a range preserves Unicode words and following spaces, and the saved link reopens", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const original = "echo café echo tail";
  const field = await editableNote(ui, original);
  const surface = await choose(ui);
  const pointer = pointerDriver(surface, 0);
  pointer("down", 7);
  pointer("move", 11);
  await nextTick();
  assert.ok(ui.nodes().some(node => node.text === "Attach ink to “café echo”."));
  pointer("up", 11);
  await new Promise(setImmediate);
  await publish(ui);
  assert.equal(field.value, `echo [café echo](${asset} "Ink") tail`);
  const saving = ui.button("Save").props.onClick();
  const write = take(ui, "save_note");
  assert.equal(write.args.source, field.value);
  write.resolve({ ...write.args, outcome: "committed" });
  await new Promise(setImmediate);
  take(ui, "read_note").resolve({ session: "1", path: "A.md", revision: "second", content: write.args.source });
  await saving;
  const wrap = ui.button("Open ink: Ink");
  wrap.props.onClick({ currentTarget: wrap });
  await new Promise(setImmediate);
  const read = take(ui, "read_sketch");
  assert.deepEqual(read.args, { session: "1", path: "A.md", revision: "second", asset });
  assert.ok(ui.nodes().some(node => node.text === "café echo"));
  read.reject("sketch_unavailable");
});

test("keyboard placement inserts between paragraphs without losing text, and Escape restores source focus", async t => {
  const ui = mount("Linux x86_64");
  t.after(() => ui.unmount());
  const original = "First\n\nSecond";
  const field = await editableNote(ui, original);
  field.setSelectionRange(6, 6);
  const picker = await choose(ui, true, field);
  await key(picker, "Escape");
  assert.equal(ui.focused, field);
  assert.equal(field.value, original);
  assert.equal(ui.calls.length, 0);

  const surface = await choose(ui, true, field);
  await key(surface, "Enter");
  await publish(ui);
  assert.equal(field.value, `First\n![Ink](${asset})\nSecond`);
});

test("ink attaches after keyboard range selection; unsupported range stays in placement until canceled", async t => {
  const ui = mount("Linux x86_64");
  t.after(() => ui.unmount());
  const original = "one **bold** end";
  const field = await editableNote(ui, original);
  field.setSelectionRange(0, 0);
  let surface = await choose(ui, true, field);
  for (let i = 0; i < 6; i++) await key(surface, "ArrowRight", { shiftKey: true });
  await key(surface, "Enter");
  assert.ok(ui.nodes().some(node => /plain words without formatting marks/.test(node.text)));
  assert.equal(field.value, original);
  assert.equal(ui.calls.length, 0);
  await key(surface, "Escape");

  surface = await choose(ui, true, field);
  for (let i = 0; i < 3; i++) await key(surface, "ArrowRight", { shiftKey: true });
  await key(surface, "Enter");
  await publish(ui);
  assert.equal(field.value, `[one](${asset} "Ink") **bold** end`);
  assert.ok(ui.nodes().some(node => node.tag === "strong" && node.text === "bold"
    || node.tag === "strong" && node.children.some(child => child.text === "bold")));
});

test("changing the draft or closing its split invalidates the original pending insertion", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const primary = await editableNote(ui, "Left");
  const split = await splitChoice(ui, "A.md", "B.md");
  const pending = split.props.onClick();
  take(ui, "read_note").resolve({ session: "1", path: "B.md", revision: "right", content: "Right" });
  await pending;
  await ui.button("Edit Source").props.onClick();
  const right = ui.nodes().find(node => node.props.id === "beside-source-draft");
  right.focus();
  assert.ok(editorKey(right, "l", "KeyL", { shiftKey: true }));
  await nextTick();
  ui.button("Ink").props.onClick();
  await nextTick();
  const surface = ui.nodes().find(node => node.props["aria-label"] === "Place ink in Markdown");
  await ui.button("Close split").props.onClick();
  await key(surface, "Enter");
  assert.equal(primary.value, "Left");
  assert.equal(right.value, "Right");
  assert.equal(ui.calls.length, 0);
  assert.ok(!ui.nodes().some(node => node.props.role === "dialog"));

  primary.focus();
  assert.ok(editorKey(primary, "l", "KeyL", { shiftKey: true }));
  await nextTick();
  ui.button("Ink").props.onClick();
  await nextTick();
  const stale = ui.nodes().find(node => node.props["aria-label"] === "Place ink in Markdown");
  editInput(primary, "insertText", "Changed outside the placement", 29);
  await key(stale, "Enter");
  assert.equal(primary.value, "Changed outside the placement");
  assert.equal(ui.calls.length, 0);
});

test("direct Add Ink does not replace an existing text selection", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Keep this");
  field.setSelectionRange(0, 4);
  await ui.button("Add Ink").props.onClick();
  await publish(ui);
  assert.equal(field.value, `Keep![Ink](${asset}) this`);
});
