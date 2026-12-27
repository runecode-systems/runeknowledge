import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { HEIGHT, WIDTH, MAX_BYTES, MAX_POINTS, MAX_TOTAL_POINTS, runsOf, sample, Sketch, strokePath, toolFor } from "../src/sketch-ink.ts";
import { decode, encode } from "../src/sketch-svg.ts";
import { startInkBox } from "../src/ink-window.ts";
import { inkReferences, isSketchAsset, sketchAt, sketchReference, validInkTitle } from "../src/sketch-reference.ts";
import { editInput, editableNote, editorKey, mount, splitChoice } from "./renderer-harness.mjs";

const oldAsset = "rkn-sketch-" + "a".repeat(32) + ".svg";
const newAsset = "rkn-sketch-" + "b".repeat(32) + ".svg";
const ink = encode([[sample(10, 20, 0.4), sample(20, 25, 0.6)]]);
const decodeRuns = source => decode(source).flatMap(runsOf);
const paintedInk = encode([["#182525", 30, 100, [decode(ink)[0]]]]);
const range = (start, end = start) => ({ start, end, direction: "none", scroll: 0 });

function takeCall(ui, command) {
  const call = ui.calls.shift();
  assert.equal(call?.command, command);
  return call;
}

function drawingSurface(ui, t) {
  const svg = ui.nodes().find(node => node.tag === "svg" && node.props["aria-label"] === "Ink drawing surface");
  svg.getScreenCTM = () => ({ inverse: () => ({}) });
  const originalDOMPoint = globalThis.DOMPoint;
  globalThis.DOMPoint = class {
    constructor(x, y) { this.x = x; this.y = y; }
    matrixTransform() { return this; }
  };
  t.after(() => { globalThis.DOMPoint = originalDOMPoint; });
  return svg;
}

test("note Save button and capture shortcut preserve unpublished ink until it is added", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Prose");
  field.setSelectionRange(5, 5);
  await ui.button("Add Ink").props.onClick();
  const svg = drawingSurface(ui, t);
  const pen = { pointerType: "pen", button: 0, buttons: 1, pointerId: 1, clientX: 10, clientY: 20,
    pressure: 0.4, preventDefault() {} };
  svg.props.onPointerdown(pen);
  svg.props.onPointerup(pen);
  await nextTick();
  let prevented = false;
  const shortcut = { key: "s", metaKey: true, preventDefault() { prevented = true; } };

  const save = ui.button("Save");
  assert.equal(save.props.disabled, true);
  await save.props.onClick();
  await ui.dispatch("keydown", shortcut);
  assert.equal(prevented, true);
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.nodes().find(node => node.props["aria-label"] === "Ink drawing surface"), svg);
  assert.equal(field.value, "Prose");

  ui.button("Add to note").props.onClick();
  const publication = takeCall(ui, "publish_sketch");
  assert.deepEqual(decodeRuns(publication.args.svg), [[sample(10, 20, 0.4)]]);
  await ui.dispatch("keydown", shortcut);
  assert.equal(ui.calls.length, 0);
  publication.resolve({ asset: newAsset });
  await new Promise(setImmediate);

  assert.equal(ui.button("Save").props.disabled, false);
  await ui.dispatch("keydown", shortcut);
  const write = takeCall(ui, "save_note");
  assert.equal(write.args.source, "Prose" + sketchReference(newAsset));
  write.resolve({ ...write.args, outcome: "unchanged" });
});

test("Markdown Commands is unavailable while the real source field is hidden, including after closing an Ink reference", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const link = sketchReference(oldAsset);
  const source = "Prose " + link;
  const field = await editableNote(ui, source);
  assert.equal(ui.button("Commands").props.disabled, true);
  const reference = ui.button("Open ink: Ink");
  reference.props.onClick({ currentTarget: reference });
  await new Promise(setImmediate);
  takeCall(ui, "read_sketch").resolve(ink);
  await new Promise(setImmediate);
  ui.button("Close").props.onClick();
  await nextTick();
  assert.equal(ui.button("Commands").props.disabled, true);
  await ui.button("Commands").props.onClick(true);
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Markdown commands"));
  assert.equal(field.value, source);

  await ui.button("Raw Markdown").props.onClick();
  assert.equal(ui.button("Commands").props.disabled, false);
  field.setSelectionRange(0, 5);
  await ui.button("Commands").props.onClick({ detail: 1 });
  const bold = ui.nodes().find(node => node.tag === "button" && node.props["aria-keyshortcuts"] === "Meta+B");
  assert.ok(bold);
  bold.props.onClick();
  assert.equal(field.value, "**Prose** " + link);
});

test("sketch codec checks the complete canonical file and accepts only bare sibling assets", () => {
  const strokes = decode(ink);
  assert.equal(encode(strokes), ink);
  const maximum = Array.from({ length: MAX_TOTAL_POINTS / MAX_POINTS }, () =>
    Array.from({ length: MAX_POINTS }, (_, i) => sample(i % 2 ? 959 : 960, 600, 1)));
  const full = encode(maximum);
  assert.ok(full.length < MAX_BYTES);
  assert.deepEqual(decode(full), maximum);
  assert.throws(() => decode(encode([...maximum, [[0, 0, 30]]])));
  for (const source of [
    "\uFEFF" + ink, ink + " ", ink.replace("<path", '<path onclick="x"'),
    ink.replace('fill="#182525"', 'fill="red"'), ink.replace("[100,", "[9601,"),
    "a".repeat(MAX_BYTES + 1),
  ]) assert.throws(() => decode(source));
  for (const asset of [
    "../" + oldAsset, "./" + oldAsset, oldAsset.toUpperCase(), oldAsset + "\n",
    "https://example.test/" + oldAsset, oldAsset + "#svg",
  ]) {
    assert.equal(isSketchAsset(asset), false);
    assert.equal(sketchAt(sketchReference(asset), range(3)), undefined);
  }
  assert.equal(isSketchAsset(oldAsset), true);
  const reference = sketchReference(oldAsset);
  assert.equal(sketchAt("before " + reference, range(9))?.asset, oldAsset);
  assert.equal(sketchAt(reference, range(0, reference.length))?.asset, oldAsset);
  assert.equal(sketchAt(reference, range(1, reference.length)), undefined);
  assert.equal(sketchAt(sketchReference(oldAsset, "An alternate label"), range(4))?.title, "An alternate label");
  assert.equal(sketchAt("\\" + reference, range(3)), undefined);
  assert.deepEqual(sketchAt("\\\\" + reference, range(2, 2 + reference.length)),
    { from: 2, to: 2 + reference.length, asset: oldAsset, title: "Ink", anchor: undefined });
});

test("sketch gesture history preserves an interrupted stroke and groups an eraser sweep", () => {
  assert.equal(toolFor({ button: 5, buttons: 32, pointerType: "pen" }, "pen", "draw"), "erase");
  assert.equal(toolFor({ button: 0, buttons: 1, pointerType: "mouse" }, "pen", "draw"), null);
  assert.equal(toolFor({ button: 0, buttons: 1, pointerType: "mouse" }, "mouse", "draw"), "draw");
  const sketch = new Sketch();
  assert.ok(sketch.begin(1, "draw", sample(10, 20, 0)));
  sketch.move(1, sample(20, 25, 0));
  assert.ok(sketch.finish(1));
  assert.equal(runsOf(sketch.strokes[0])[0].length, 2);
  assert.ok(sketch.begin(2, "erase", sample(0, 22, 0)));
  sketch.move(2, sample(30, 22, 0));
  sketch.finish(2);
  assert.equal(sketch.strokes.length, 0);
  sketch.undo();
  assert.equal(sketch.strokes.length, 1);
  sketch.undo();
  assert.equal(sketch.strokes.length, 0);
  sketch.redo();
  assert.equal(sketch.strokes.length, 1);
});

test("new sketch publishes visible pen work as one source transaction before explicit Save", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const source = "before after";
  const field = await editableNote(ui, source);
  if (source.includes("![Ink](")) await ui.button("Raw Markdown").props.onClick();
  field.setSelectionRange(7, 7, "none");
  await ui.button("Add Ink").props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.focused.props["aria-label"], "Ink editor");
  ui.button("Close").props.onClick();
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.equal(field.value, source);
  assert.equal(ui.focused, field);
  await ui.button("Add Ink").props.onClick();
  const svg = drawingSurface(ui, t);
  const pen = { pointerType: "pen", button: 0, buttons: 1, pointerId: 1, clientX: 10, clientY: 20,
    pressure: 0.4, preventDefault() {} };
  svg.props.onPointerdown({ ...pen, pointerType: "touch" });
  assert.equal(svg.hasPointerCapture(1), false);
  svg.props.onPointerdown(pen);
  assert.equal(svg.hasPointerCapture(1), true);
  svg.props.onPointermove({ ...pen, clientX: 20, clientY: 25, pressure: 0.6 });
  svg.props.onPointercancel(pen);
  await nextTick();
  assert.ok(ui.nodes().some(node => node.text === "Input canceled. Visible edits kept."));
  ui.button("Add to note").props.onClick();
  const call = takeCall(ui, "publish_sketch");
  assert.deepEqual(call.args, { session: "1", path: "A.md", revision: "first", svg: paintedInk });
  call.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  const inserted = "before " + sketchReference(newAsset) + "after";
  assert.equal(field.value, inserted);
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.focused.props["aria-label"], "Open ink: Ink");
  await ui.button("Raw Markdown").props.onClick();
  assert.equal(ui.focused, field);
  assert.ok(editorKey(field, "z", "KeyZ"));
  assert.equal(field.value, source);
  assert.equal(field.selectionStart, 7);
  assert.ok(editorKey(field, "z", "KeyZ", { shiftKey: true }));
  assert.equal(field.value, inserted);
  const saving = ui.button("Save").props.onClick();
  const save = takeCall(ui, "save_note");
  assert.deepEqual(save.args, { session: "1", path: "A.md", revision: "first", source: inserted });
  save.resolve({ ...save.args, outcome: "busy" });
  await saving;
});

test("confirmed close cancellation preserves unfinished ink for publication", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Original");
  field.setSelectionRange(3, 3, "none");
  await ui.button("Add Ink").props.onClick();
  const panel = ui.focused;
  const svg = drawingSurface(ui, t);
  const pen = { pointerType: "pen", pointerId: 1, button: 0, buttons: 1,
    clientX: 10, clientY: 20, pressure: 0.4, preventDefault() {} };
  svg.props.onPointerdown(pen);
  svg.props.onPointermove({ ...pen, clientX: 20, clientY: 25, pressure: 0.6 });
  svg.props.onPointerup({ ...pen, clientX: 20, clientY: 25, pressure: 0.6 });

  const closing = ui.requestClose();
  const validation = takeCall(ui, "close_with_drafts");
  const publish = ui.button("Add to note");
  publish.props.onClick();
  assert.equal(ui.calls.length, 0);

  validation.reject("close_expired");
  await new Promise(setImmediate);
  const cancellation = takeCall(ui, "cancel_draft_close");
  assert.equal(cancellation.args.attempt, validation.args.attempt);
  assert.equal(publish.props["aria-disabled"], true);
  publish.props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.equal(field.value, "Original");

  cancellation.resolve(true);
  await closing;
  await nextTick();
  panel.focus();
  assert.equal(publish.props["aria-disabled"], false);
  publish.props.onClick();
  const publication = takeCall(ui, "publish_sketch");
  assert.deepEqual(publication.args, { session: "1", path: "A.md", revision: "first", svg: paintedInk });
  publication.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  assert.equal(field.value, "Ori" + sketchReference(newAsset) + "ginal");
  assert.equal(ui.calls.length, 0);
});

test("mouse-classified input gets a hint in Pen only and inks after selecting fixed-width mode", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Add Ink").props.onClick();
  const svg = drawingSurface(ui, t);
  const input = ui.nodes().find(node => node.tag === "select" && node.props.value === "pen");
  const status = ui.nodes().find(node => node.props["aria-label"] === "Ink note status");
  const press = { pointerType: "mouse", button: 0, buttons: 1, pointerId: 1,
    clientX: 10, clientY: 20, pressure: 0.4, preventDefault() {} };
  const release = { ...press, buttons: 0, clientX: 20, clientY: 25, pressure: 0 };

  svg.props.onPointerdown(press);
  assert.equal(svg.hasPointerCapture(1), false);
  svg.props.onPointerup(release);
  await nextTick();
  assert.equal(input.props.value, "pen");
  assert.ok(!svg.children.some(path => path.props.d));
  assert.match(status.children.find(node => node.tag === "p").text,
    /reported as mouse input.*Mouse or trackpad/);

  input.props.onChange({ target: { value: "mouse" } });
  await nextTick();
  assert.equal(status.children.find(node => node.tag === "p").text, "Add ink, then Save the note to keep it.");
  svg.props.onPointerdown(press);
  assert.equal(svg.hasPointerCapture(1), true);
  svg.props.onPointerup(release);
  ui.button("Add to note").props.onClick();
  assert.equal(takeCall(ui, "publish_sketch").args.svg,
    encode([["#182525", 30, 100, [[sample(10, 20, null), sample(20, 25, null)]]]]));
});

for (const [interruption, pointerType] of [
  ["panel departure", "pen"],
  ["window blur", "pen"],
  ["document hidden", "pen"],
  ["document hidden", "mouse"],
]) {
  test(`a DOM ${pointerType} stroke ends on ${interruption} and can be undone once`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const field = await editableNote(ui, "Original");
    await ui.button("Add Ink").props.onClick();
    const svg = drawingSurface(ui, t);
    if (pointerType === "mouse") {
      const input = ui.nodes().find(node => node.tag === "select" && node.props.value === "pen");
      input.props.onChange({ target: { value: "mouse" } });
      await nextTick();
    }
    const press = { pointerType, button: 0, buttons: 1, pointerId: 1,
      clientX: 10, clientY: 20, pressure: 0.4, preventDefault() {} };
    const paths = () => svg.children.map(path => path.props.d).filter(Boolean);
    const document = svg.ownerDocument;
    const documentInterruption = interruption === "document hidden";
    svg.props.onPointerdown(press);
    assert.equal(svg.hasPointerCapture(1), true);
    if (documentInterruption) {
      document.hidden = false;
      await ui.dispatch("visibilitychange");
      assert.equal(svg.hasPointerCapture(1), true, "a visible document keeps the contact active");
    }
    svg.props.onPointermove({ ...press, clientX: 20 });
    await nextTick();
    const visible = paths();
    assert.equal(visible.length, 1);
    if (interruption === "panel departure") field.focus();
    else if (documentInterruption) {
      document.hidden = true;
      await ui.dispatch("visibilitychange");
    } else await ui.dispatch("blur");
    assert.equal(svg.hasPointerCapture(1), false, `${interruption} releases pointer capture`);
    if (documentInterruption) {
      const status = ui.nodes().find(node => node.props["aria-label"] === "Ink note status");
      assert.equal(status.children.find(node => node.tag === "p").text, "Visible edits kept.");
    }
    svg.props.onPointermove({ ...press, clientX: 70 });
    svg.props.onPointerup({ ...press, buttons: 0, clientX: 80, pressure: 0 });
    await nextTick();
    assert.deepEqual(paths(), visible);
    if (documentInterruption) {
      document.hidden = false;
      await ui.dispatch("visibilitychange");
    }
    const undo = ui.button("Undo stroke");
    assert.equal(undo.props.disabled, false);
    undo.props.onClick();
    await nextTick();
    assert.deepEqual(paths(), []);
    assert.equal(undo.props.disabled, true);

    if (!documentInterruption) {
      await ui.dispatch("focus");
      svg.parent.focus();
    }
    const fresh = { ...press, clientX: 90 };
    svg.props.onPointerdown(fresh);
    assert.equal(svg.hasPointerCapture(1), true);
    svg.props.onPointerup(fresh);
    await nextTick();
    assert.equal(paths().length, 1);
    assert.equal(ui.calls.length, 0);
    assert.equal(field.value, "Original");
  });
}

test("sketch tool shortcuts update the pressed tool without moving focus or publishing ink", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Original");
  await ui.button("Add Ink").props.onClick();
  const panel = ui.focused;
  const svg = drawingSurface(ui, t);
  const draw = ui.nodes().find(node => node.props["aria-keyshortcuts"] === "D");
  const erase = ui.nodes().find(node => node.props["aria-keyshortcuts"] === "E");
  const press = async (key, options) => {
    let handled = false;
    panel.props.onKeydown({ key, target: ui.focused, preventDefault() { handled = true; }, ...options });
    await nextTick();
    return handled;
  };
  const stroke = (id, points) => {
    const sampleAt = ([clientX, clientY]) => ({
      clientX, clientY, pointerId: id, pointerType: "pen", pressure: 0.5, button: 0, buttons: 1,
      preventDefault() {},
    });
    svg.props.onPointerdown(sampleAt(points[0]));
    for (const point of points.slice(1, -1)) svg.props.onPointermove(sampleAt(point));
    svg.props.onPointerup(sampleAt(points.at(-1)));
  };
  const visiblePaths = () => svg.children.filter(path => path.props.d).length;

  assert.equal(draw.props["aria-pressed"], true);
  assert.equal(await press("e", { ctrlKey: true }), false);
  assert.equal(await press("e", { isComposing: true }), false);
  assert.equal(await press("e", { target: { tagName: "SELECT" } }), false);
  assert.equal(erase.props["aria-pressed"], false);
  // Three lines of ink and a two-box diagram with a connector.
  for (const [id, y] of [65, 115, 165].entries()) {
    stroke(id + 1, [[40, y], [55, y - 15], [70, y], [85, y - 15], [100, y]]);
  }
  stroke(4, [[40, 275], [260, 275], [260, 400], [40, 400], [40, 275]]);
  stroke(5, [[415, 275], [635, 275], [635, 400], [415, 400], [415, 275]]);
  stroke(6, [[260, 335], [415, 335], [390, 320], [415, 335], [390, 350]]);
  await nextTick();
  assert.equal(visiblePaths(), 6);
  assert.equal(await press("e"), true);
  assert.equal(erase.props["aria-pressed"], true);
  assert.equal(draw.props["aria-pressed"], false);
  assert.equal(ui.focused, panel);
  stroke(7, [[335, 320], [335, 335], [335, 350]]);
  await nextTick();
  assert.equal(visiblePaths(), 5);
  assert.equal(await press("d"), true);
  assert.equal(draw.props["aria-pressed"], true);
  stroke(8, [[260, 340], [415, 340]]);
  await nextTick();
  assert.equal(visiblePaths(), 6);
  erase.props.onClick();
  await nextTick();
  assert.equal(erase.props["aria-pressed"], true);
  assert.equal(await press("Escape"), true);
  assert.equal(ui.focused, field);
  assert.equal(field.value, "Original");
  assert.equal(ui.calls.length, 0);
});

test("reopening reads the addressed asset and replaces only the exact selected reference", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const reference = sketchReference(oldAsset);
  const source = reference + "\n" + reference;
  const field = await editableNote(ui, source);
  if (source.includes("![Ink](")) await ui.button("Raw Markdown").props.onClick();
  field.setSelectionRange(reference.length + 1, source.length, "backward");
  const opening = ui.button("Add Ink").props.onClick();
  await nextTick();
  const read = takeCall(ui, "read_sketch");
  assert.deepEqual(read.args, { session: "1", path: "A.md", revision: "first", asset: oldAsset });
  read.resolve({ svg: ink });
  await opening;
  await nextTick();
  const svg = ui.nodes().find(node => node.props["aria-label"] === "Ink drawing surface");
  assert.ok(svg.children.some(path => path.props.d?.startsWith("M")));
  ui.button("Add to note").props.onClick();
  const publish = takeCall(ui, "publish_sketch");
  assert.equal(publish.args.svg, ink);
  publish.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  assert.equal(field.value, reference + "\n" + sketchReference(newAsset));
  assert.ok(editorKey(field, "z", "KeyZ"));
  assert.equal(field.value, source);
  assert.deepEqual([field.selectionStart, field.selectionEnd, field.selectionDirection],
    [reference.length + 1, source.length, "backward"]);
});

test("publish with a moved anchor explains how to reopen without calling native code", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Original");
  field.setSelectionRange(3, 3, "none");
  await ui.button("Add Ink").props.onClick();
  // Some selection changes are only discovered by the publish preflight.
  field.setSelectionRange(1, 2, "backward");
  ui.button("Add to note").props.onClick();
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.equal(field.value, "Original");
  assert.equal(ui.button("Add to note").props["aria-disabled"], true);
  assert.ok(ui.nodes().some(node => /anchor changed.*Close the ink.*open it again/.test(node.text)));
});

test("focus preflight and native busy feedback leave the ink available for a safe retry", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const source = sketchReference(oldAsset);
  const field = await editableNote(ui, source);
  if (source.includes("![Ink](")) await ui.button("Raw Markdown").props.onClick();
  field.setSelectionRange(12, 12, "none");
  const opening = ui.button("Add Ink").props.onClick();
  await nextTick();
  takeCall(ui, "read_sketch").resolve({ svg: ink });
  await opening;
  await nextTick();
  const svg = ui.nodes().find(node => node.props["aria-label"] === "Ink drawing surface");
  const panel = ui.nodes().find(node => node.props.role === "dialog" && node.props.id?.endsWith("-sketch"));
  const status = ui.nodes().find(node => node.props["aria-label"] === "Ink note status");
  assert.ok(ui.nodes().indexOf(status) > ui.nodes().indexOf(svg));
  const publish = ui.button("Add to note");
  const publishClick = () => publish.props.onClick({ currentTarget: publish });

  const document = field.ownerDocument;
  document.hasFocus = () => false;
  publishClick();
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.match(status.children[0].text, /Focus the ink window.*Add to note again/);

  document.hasFocus = () => true;
  publishClick();
  const busy = takeCall(ui, "publish_sketch");
  await nextTick();
  assert.equal(status.children[0].text, "Adding ink…");
  let attempt = busy;
  for (const code of ["sketch_busy", "picker_busy"]) {
    attempt.reject(code);
    await new Promise(setImmediate);
    assert.equal(status.children[0].text, "Ink storage is busy. Wait a moment, then try Add to note again.");
    assert.equal(field.value, source);
    assert.ok(svg.children.some(path => path.props.d?.startsWith("M")));
    assert.equal(publish.props["aria-disabled"], false);

    publishClick();
    attempt = takeCall(ui, "publish_sketch");
    assert.deepEqual(attempt.args, busy.args);
  }
  assert.equal(attempt.args.svg, ink);
  attempt.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  assert.equal(field.value, sketchReference(newAsset));
  assert.equal(ui.calls.length, 0);
});

for (const [race, failure] of [
  ["selection moved", "sketch_busy"],
  ["panel focus moved", "sketch_name_exists"],
  ["window blurred and refocused", "sketch_busy"],
  ["selection moved", "unknown_failure"],
]) {
  test(`publication failure ${failure} after ${race} shows the applicable recovery`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const field = await editableNote(ui, "Original");
    field.setSelectionRange(3, 3, "none");
    await ui.button("Add Ink").props.onClick();
    const panel = ui.focused;
    const status = ui.nodes().find(node => node.props["aria-label"] === "Ink note status");
    const publish = ui.button("Add to note");
    publish.props.onClick();
    const pending = takeCall(ui, "publish_sketch");
    if (race === "selection moved") field.setSelectionRange(1, 2, "backward");
    if (race === "panel focus moved") field.focus();
    if (race === "window blurred and refocused") {
      await ui.dispatch("blur");
      await ui.dispatch("focus");
    }
    pending.reject(failure);
    await new Promise(setImmediate);
    assert.match(status.children[0].text, failure === "unknown_failure"
      ? /Check the note’s folder for a new rkn-sketch/
      : /Close the ink and open it again at the intended insertion point/);
    assert.equal(publish.props["aria-disabled"], true);
    assert.equal(field.value, "Original");
    assert.equal(ui.calls.length, 0);
  });
}

test("invalid SVG, invalid asset replies, and canceled reads leave the source untouched", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const source = sketchReference(oldAsset);
  const field = await editableNote(ui, source);
  if (source.includes("![Ink](")) await ui.button("Raw Markdown").props.onClick();
  field.setSelectionRange(12, 12, "none");
  let opening = ui.button("Add Ink").props.onClick();
  await nextTick();
  takeCall(ui, "read_sketch").resolve({ svg: ink + "<script/>" });
  await opening;
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Ink drawing surface"));
  assert.ok(ui.nodes().some(node => node.text === "Could not open this ink for the current note revision."));
  ui.button("Close").props.onClick();
  await nextTick();

  opening = ui.button("Add Ink").props.onClick();
  await nextTick();
  const canceled = takeCall(ui, "read_sketch");
  ui.button("Close").props.onClick();
  canceled.resolve({ svg: ink });
  await opening;
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Ink drawing surface"));
  assert.equal(ui.calls.length, 0);
  assert.equal(field.value, source);
  assert.equal(field.selectionStart, 12);

  const unsafe = sketchReference("../" + oldAsset);
  editInput(field, "insertText", unsafe, unsafe.length);
  await nextTick();
  await ui.button("Add Ink").props.onClick();
  assert.equal(ui.calls.length, 0);
  ui.button("Add to note").props.onClick();
  takeCall(ui, "publish_sketch").resolve({ asset: "../" + newAsset });
  await new Promise(setImmediate);
  assert.equal(field.value, unsafe);
  assert.ok(ui.nodes().some(node => /Check the note’s folder for a new rkn-sketch-\*\.svg before trying again/.test(node.text)));
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Ink reference for A.md"));
});

test("a failed window-close cancellation stays actionable with Ink expanded", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Add Ink").props.onClick();
  ui.button("Expand").props.onClick();
  await nextTick();
  assert.equal(ui.button("Restore").props["aria-pressed"], true);

  const closing = ui.requestClose();
  const validation = takeCall(ui, "close_with_drafts");
  validation.reject("close_expired");
  await new Promise(setImmediate);
  const cancellation = takeCall(ui, "cancel_draft_close");
  cancellation.reject("close_unavailable");
  await closing;
  await nextTick();

  const main = ui.nodes().find(node => node.tag === "main");
  const retry = ui.button("Retry close cancellation");
  assert.equal(main.props.inert, true);
  assert.equal(retry.parent.props.class, "close-recovery");
  assert.equal(retry.parent.props.role, "status");
  assert.equal(main.contains(retry), false);
  const retrying = retry.props.onClick();
  const confirm = takeCall(ui, "cancel_draft_close");
  assert.deepEqual(confirm.args, cancellation.args);
  confirm.resolve(true);
  await retrying;
  await nextTick();
  assert.equal(main.props.inert, false);
  assert.equal(ui.button("Restore").props["aria-pressed"], true);
});

for (const race of ["selection", "text changed and undone", "IME", "closing ink and then saving", "focus moved", "close cancelled"]) {
  test(`late publication preserves the source after ${race}`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const field = await editableNote(ui, "Original");
    field.setSelectionRange(3, 3, "none");
    await ui.button("Add Ink").props.onClick();
    ui.button("Add to note").props.onClick();
    const pending = takeCall(ui, "publish_sketch");
    if (race === "focus moved") field.focus();
    if (race === "selection") field.setSelectionRange(1, 2, "backward");
    if (race === "text changed and undone") {
      field.focus();
      editInput(field, "insertText", "Ori!ginal", 4);
      assert.ok(editorKey(field, "z", "KeyZ"));
    }
    if (race === "IME") {
      field.focus();
      field.props.onCompositionstart();
      editInput(field, "insertCompositionText", "Ori字ginal", 4, { isComposing: true });
    }
    if (race === "closing ink and then saving") {
      await nextTick();
      ui.button("Close").props.onClick();
      await nextTick();
      const saving = ui.button("Save").props.onClick();
      takeCall(ui, "save_note").resolve({ session: "1", path: "A.md", revision: "first", outcome: "stale" });
      await saving;
    }
    if (race === "close cancelled") {
      const closing = ui.requestClose();
      takeCall(ui, "close_with_drafts").reject("close_expired");
      await new Promise(setImmediate);
      takeCall(ui, "cancel_draft_close").resolve(true);
      await closing;
    }
    const before = [field.value, field.selectionStart, field.selectionEnd, field.selectionDirection, ui.focused];
    pending.resolve({ asset: newAsset });
    await new Promise(setImmediate);
    assert.deepEqual([field.value, field.selectionStart, field.selectionEnd, field.selectionDirection, ui.focused], before);
    assert.equal(ui.nodes().find(node => node.props["aria-label"] === "Ink reference for A.md")?.props.value,
      sketchReference(newAsset));
    if (race === "closing ink and then saving") {
      assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Ink drawing surface"));
    } else {
      assert.ok(ui.nodes().some(node => /Ink was added to disk\. Copy the reference shown/.test(node.text)));
      assert.equal(ui.button("Add to note").props["aria-disabled"], true);
    }
    assert.equal(ui.calls.length, 0);
  });
}

test("split editors publish independently and a closed pane reports its late asset in the shell", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const left = await editableNote(ui, "Same");
  const button = await splitChoice(ui, "A.md", "B.md");
  const opening = button.props.onClick();
  takeCall(ui, "read_note").resolve({ session: "1", path: "B.md", revision: "right", content: "Same" });
  await opening;
  await ui.button("Edit Source").props.onClick();
  const right = ui.nodes().find(node => node.props.id === "beside-source-draft");
  for (const [field, other] of [[left, right], [right, left]]) {
    field.focus();
    field.setSelectionRange(0, 4, "forward");
    assert.ok(editorKey(field, "b", "KeyB"));
    assert.equal(field.value, "**Same**");
    assert.equal(other.value, "Same");
    assert.ok(editorKey(field, "z", "KeyZ"));
  }
  const editor = right.parent.parent.parent;
  const insert = editor.children[0].children.find(node => node.text === "Add Ink");
  right.setSelectionRange(0, 0, "none");
  await insert.props.onClick();
  ui.button("Add to note").props.onClick();
  const first = takeCall(ui, "publish_sketch");
  assert.deepEqual(first.args, { session: "1", path: "B.md", revision: "right", svg: encode([]) });
  first.resolve({ asset: oldAsset });
  await new Promise(setImmediate);
  assert.equal(right.value, sketchReference(oldAsset) + "Same");
  assert.equal(left.value, "Same");

  await insert.props.onClick();
  ui.button("Add to note").props.onClick();
  const second = takeCall(ui, "publish_sketch");
  await ui.button("Close split").props.onClick();
  second.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  assert.equal(left.value, "Same");
  assert.equal(ui.nodes().find(node => node.props["aria-label"] === "Ink reference for B.md")?.props.value,
    sketchReference(newAsset));
});

test("a closed split reports uncertain publication for the original note without altering the remaining draft", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const left = await editableNote(ui, "Left");
  const split = await splitChoice(ui, "A.md", "B.md");
  const opening = split.props.onClick();
  takeCall(ui, "read_note").resolve({ session: "1", path: "B.md", revision: "right", content: "Right" });
  await opening;
  await ui.button("Edit Source").props.onClick();
  const right = ui.nodes().find(node => node.props.id === "beside-source-draft");
  const insert = right.parent.parent.parent.children[0].children.find(node => node.text === "Add Ink");
  await insert.props.onClick();
  ui.button("Add to note").props.onClick();
  const pending = takeCall(ui, "publish_sketch");
  await ui.button("Close split").props.onClick();
  left.focus();
  editInput(left, "insertText", "Left draft", 10);
  await nextTick();
  pending.reject("sketch_publication_uncertain");
  await new Promise(setImmediate);
  const notices = ui.nodes().find(node => node.props["aria-label"] === "Ink publication notices");
  assert.match(ui.nodes().find(node => notices.contains(node) && node.props.role === "status")?.text,
    /B\.md in Fictional Notebook.*Check the note’s folder/);
  assert.equal(left.value, "Left draft");
  assert.equal(left.selectionStart, 10);
  assert.equal(ui.focused, left);
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Ink reference for B.md"));
  assert.equal(ui.calls.length, 0);
});

test("a late malformed publish reply keeps its Notebook label after editor close and replacement", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Add Ink").props.onClick();
  ui.button("Add to note").props.onClick();
  const pending = takeCall(ui, "publish_sketch");
  await ui.button("Cancel").props.onClick();
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve({ session: "2", paths: ["A.md"], diagnosticCount: 0, label: "Replacement Notebook" });
  await picking;
  const opening = ui.button("A.md").props.onClick();
  takeCall(ui, "read_note").resolve({ session: "2", path: "A.md", revision: "replacement", content: "Replacement" });
  await opening;
  await ui.button("Edit Source").props.onClick();
  const field = ui.nodes().find(node => node.tag === "textarea");
  const focus = ui.focused;
  pending.resolve({ asset: "" });
  await new Promise(setImmediate);
  const notices = ui.nodes().find(node => node.props["aria-label"] === "Ink publication notices");
  assert.match(ui.nodes().find(node => notices.contains(node) && node.props.role === "status")?.text,
    /A\.md in Fictional Notebook.*Check the note’s folder/);
  assert.equal(field.value, "Replacement");
  assert.equal(ui.focused, focus);
  assert.equal(ui.calls.length, 0);
});

test("Linux sketch accepts first contact and pen reentry, with one native split owner", async t => {
  let offset = 10;
  const ui = mount("Linux x86_64", false, svg => {
    svg.getScreenCTM = () => ({ a: 1, b: 0, c: 0, d: 1, e: offset, f: 20,
      inverse: () => ({ left: offset, top: 20 }) });
    svg.getBoundingClientRect = () => ({ left: offset - 1, top: 19, right: 501, bottom: 301 });
  });
  const originalDOMPoint = globalThis.DOMPoint;
  globalThis.DOMPoint = class {
    constructor(x, y) { this.x = x; this.y = y; }
    matrixTransform({ left, top }) { return { x: this.x - left, y: this.y - top }; }
  };
  t.after(() => {
    ui.unmount();
    globalThis.DOMPoint = originalDOMPoint;
  });
  const left = await editableNote(ui, "Source");
  const split = await splitChoice(ui, "A.md", "B.md");
  const opening = split.props.onClick();
  takeCall(ui, "read_note").resolve({ session: "1", path: "B.md", revision: "right", content: "Other" });
  await opening;
  await ui.button("Edit Source").props.onClick();
  const right = ui.nodes().find(node => node.props.id === "beside-source-draft");
  const insert = field => field.parent.parent.parent.children[0].children.find(node => node.text === "Add Ink");
  const canvas = () => ui.nodes().filter(node => node.props["aria-label"] === "Ink drawing surface").at(-1);
  function arm() {
    const call = takeCall(ui, "set_sketch_pen");
    assert.deepEqual(call.args.bounds, { left: offset, top: 20, right: 501, bottom: 301 });
    call.resolve();
    const receive = call.args.channel.onmessage;
    const generation = call.args.generation;
    let sequence = 0;
    return {
      generation,
      send(phase, point = {}, overrides = {}) {
        receive({ phase, generation, sequence: ++sequence, ...point, ...overrides });
      },
      inject: receive,
    };
  }
  function disarm(generation) {
    const call = takeCall(ui, "set_sketch_pen");
    assert.deepEqual(call.args, { generation });
    call.resolve();
  }
  const point = (x, y, pressure, eraser = false) => ({ x, y, pressure, eraser });

  await insert(left).props.onClick();
  const svg = canvas();
  // The first press arrives before an animation frame or any tool click.
  const initial = arm();
  initial.send("down", point(80, 80, 0.2));
  initial.send("up");
  await nextTick();
  assert.equal(svg.children.filter(path => path.props.d).length, 1);
  // Move focus outside the canvas and return directly with the pen.
  initial.send("down", point(100, 80, 0.3));
  await nextTick();
  const interrupted = svg.children.map(path => path.props.d).filter(Boolean);
  left.focus();
  initial.send("move", point(300, 80, 1));
  initial.send("up");
  await ui.frame();
  assert.equal(ui.calls.length, 0);
  assert.deepEqual(svg.children.map(path => path.props.d).filter(Boolean), interrupted);
  ui.button("Undo stroke").props.onClick();
  await nextTick();
  assert.equal(svg.children.filter(path => path.props.d).length, 1);
  initial.send("down", point(120, 80, 0.3));
  initial.send("up");
  await nextTick();
  assert.equal(svg.children.filter(path => path.props.d).length, 2);
  ui.button("Undo stroke").props.onClick();
  ui.button("Undo stroke").props.onClick();
  await nextTick();
  assert.equal(svg.children.filter(path => path.props.d).length, 0);

  const summary = ui.nodes().find(node => node.tag === "summary" && node.parent.props.class === "ink-palette");
  const togglePalette = () => summary.props.onClick({ preventDefault() {} });
  const hex = () => ui.nodes().find(node => node.props.class === "ink-hex");
  togglePalette();
  const pause = takeCall(ui, "set_sketch_pen");
  assert.ok(pause.args.generation > initial.generation);
  assert.deepEqual(Object.keys(pause.args), ["generation"]);
  initial.send("down", point(100, 80, 1));
  initial.send("up");
  await ui.frame();
  assert.equal(hex(), undefined);
  assert.equal(svg.children.some(path => path.props.d), false);
  pause.resolve(true);
  await new Promise(setImmediate);
  hex().props.onInput({ target: { value: "#a1b2c3" } });
  await ui.dispatch("resize");
  assert.equal(hex().props.value, "#a1b2c3");
  assert.equal(ui.calls.length, 0);
  hex().props.onInput({ target: { value: "#182525" } });
  async function escapeFrom(control, pausedGeneration) {
    control.focus();
    assert.equal(ui.focused, control);
    const escape = { key: "Escape", target: control,
      stopPropagation() { this.stopped = true; }, preventDefault() { this.prevented = true; } };
    for (let target = control; target && !escape.stopped; target = target.parent) {
      escape.currentTarget = target;
      target.props?.onKeydown?.(escape);
    }
    assert.equal(escape.stopped, true);
    assert.equal(escape.prevented, true);
    assert.equal(ui.focused, summary);
    assert.equal(ui.calls.length, 0);
    await new Promise(setImmediate);
    assert.equal(hex(), undefined);
    assert.equal(svg.isConnected, true);
    assert.ok(arm().generation > pausedGeneration);
  }
  const pin = ui.nodes().find(node => node.props["aria-label"]?.startsWith("Pinned color 1,"));
  await escapeFrom(pin, pause.args.generation);
  const width = ui.nodes().find(node => node.props["aria-valuetext"] === "3 px");
  const grip = ui.nodes().find(node => node.props.class === "floating-panel-grip");
  for (const sibling of [width, grip]) {
    togglePalette();
    const pause = takeCall(ui, "set_sketch_pen");
    pause.resolve(true);
    await new Promise(setImmediate);
    assert.ok(hex());
    await escapeFrom(sibling, pause.args.generation);
  }

  togglePalette();
  takeCall(ui, "set_sketch_pen").reject("pen_disarm_unconfirmed");
  await new Promise(setImmediate);
  assert.equal(hex(), undefined);
  assert.ok(ui.nodes().some(node => node.text.includes("Try opening Color again.")));
  const recovered = arm();

  // Native reentry can start after keyboard focus returns to the source.
  left.focus();
  assert.equal(ui.focused, left);
  recovered.send("down", point(140, 80, 0.4));
  await nextTick();
  const ink = () => svg.children.map(path => path.props.d).filter(Boolean);
  const beforeDeparture = ink();
  assert.equal(beforeDeparture.length, 1);
  right.focus();
  recovered.send("move", point(300, 80, 1));
  recovered.send("up");
  await ui.frame();
  assert.deepEqual(ink(), beforeDeparture);
  assert.equal(ui.calls.length, 0);
  const undo = ui.button("Undo stroke");
  undo.props.onClick();
  await nextTick();
  assert.deepEqual(ink(), []);
  assert.equal(undo.props.disabled, true);
  recovered.send("down", point(150, 80, 0.5));
  recovered.send("up");
  await nextTick();
  assert.equal(ink().length, 1);
  undo.props.onClick();
  await nextTick();

  // Layout can shift before a refresh frame or a scroll/resize event.
  offset = 12;
  recovered.send("down", point(20, 40, 1));
  const first = arm();
  assert.ok(!svg.children.some(path => path.props.d));
  for (const pointerType of ["mouse", "touch", "pen"]) {
    svg.props.onPointerdown({ pointerType, pointerId: 1, button: 0, buttons: 1 });
    assert.equal(svg.hasPointerCapture(1), false);
  }
  await nextTick();
  assert.ok(!ui.nodes().some(node => /reported as mouse input/.test(node.text)));
  first.inject({ phase: "down", generation: first.generation - 1, sequence: 1, ...point(20, 40, 1) });
  first.inject({ phase: "down", generation: first.generation, sequence: 2, ...point(20, 40, 1) });
  first.send("down", point(11, 70, 0.8)); // Outside the armed clip.
  first.send("move", point(60, 70, 0.8));
  first.send("up");
  first.send("down", point(20, 40, 0.2));
  first.send("move", point(30, 40, 0.4));
  const originalHit = svg.ownerDocument.elementFromPoint;
  svg.ownerDocument.elementFromPoint = () => left;
  first.send("move", point(100, 40, 0.8)); // Covered by another control.
  svg.ownerDocument.elementFromPoint = originalHit;
  first.send("outside");
  first.send("outside");
  first.send("move", point(170, 40, 0.7));
  first.send("move", point(180, 40, 0.9));
  first.send("up");
  await nextTick();
  const paths = () => svg.children.filter(path => path.props.d).map(path => path.props.d);
  const separated = [
    strokePath([sample(8, 20, 0.2), sample(18, 20, 0.4)]),
    strokePath([sample(158, 20, 0.7), sample(168, 20, 0.9)]),
  ];
  assert.deepEqual(paths(), [separated.join("")]);
  ui.button("Undo stroke").props.onClick();
  await nextTick();
  assert.deepEqual(paths(), []);
  ui.button("Redo stroke").props.onClick();
  await nextTick();
  assert.deepEqual(paths(), [separated.join("")]);
  ui.button("Undo stroke").props.onClick();
  first.send("down", point(20, 40, 0));
  first.send("move", point(30, 45, 0.5));
  first.send("move", point(40, 50, 0.9));
  first.send("up");
  first.send("down", point(80, 80, 0.2));
  first.send("up");
  first.send("down", point(80, 80, 0.3, true));
  first.send("up");
  await nextTick();
  assert.equal(svg.children.filter(path => path.props.d).length, 1);
  ui.button("Undo stroke").props.onClick();
  await nextTick();
  assert.equal(svg.children.filter(path => path.props.d).length, 2);
  ui.button("Redo stroke").props.onClick();
  first.send("down", point(110, 70, 0.44));

  // A scroll moves the viewBox. The older route and its terminal message
  // cannot update the newer generation, including during pane transfer.
  offset = 15;
  await ui.dispatch("scroll");
  const updated = arm();
  first.send("move", point(120, 70, 1));
  first.send("up");
  right.focus();
  await ui.frame();
  assert.equal(ui.calls.length, 0);
  await insert(right).props.onClick();
  disarm(updated.generation);
  const beside = arm();
  updated.send("down", point(150, 60, 1));
  assert.equal(canvas().children.some(path => path.props.d), false);
  ui.button("Close split").props.onClick();
  await nextTick();
  disarm(beside.generation);

  svg.parent.focus();
  await nextTick();
  const reselected = arm();
  reselected.send("down", point(160, 80, 0.4));
  await nextTick();
  const beforeBlur = svg.children.map(path => path.props.d).filter(Boolean);
  await ui.dispatch("blur");
  reselected.send("move", point(300, 80, 1));
  reselected.send("up");
  await nextTick();
  assert.deepEqual(svg.children.map(path => path.props.d).filter(Boolean), beforeBlur);
  ui.button("Undo stroke").props.onClick();
  disarm(reselected.generation);
  await ui.frame();
  assert.equal(ui.calls.length, 0);
  await ui.dispatch("focus");
  const visible = arm();
  // GTK can deliver a retired route's terminal message after focus has returned.
  reselected.send("disarmed");
  svg.ownerDocument.hidden = true;
  await ui.dispatch("visibilitychange");
  disarm(visible.generation);
  await ui.frame();
  assert.equal(ui.calls.length, 0);
  svg.ownerDocument.hidden = false;
  await ui.dispatch("visibilitychange");
  const returned = arm();
  const hitTest = svg.ownerDocument.elementFromPoint;
  svg.ownerDocument.elementFromPoint = () => left;
  returned.send("down", point(100, 100, 1));
  returned.send("up");
  svg.ownerDocument.elementFromPoint = hitTest;
  returned.send("move", point(70, 100, 1)); // No contact to resume.
  returned.send("down", point(500.5, 300.5, 0.1));
  returned.send("outside");
  returned.send("cancel");
  returned.send("move", point(90, 100, 1));
  returned.send("down", point(100, 100, 0.7));
  returned.send("move", point(110, 105, 0.8));
  returned.send("up");
  returned.send("down", point(120, 100, null));
  returned.send("move", point(130, 105, null));
  returned.send("up");
  const mode = ui.nodes().find(node => node.tag === "select" && node.props.value === "pen");
  mode.props.onChange({ target: { value: "mouse" } });
  disarm(returned.generation);
  const mouse = { pointerType: "mouse", pointerId: 2, button: 0, buttons: 1,
    clientX: 200, clientY: 100, pressure: 0.9, preventDefault() {} };
  svg.props.onPointerdown(mouse);
  svg.props.onPointerup(mouse);
  mode.props.onChange({ target: { value: "pen" } });
  await nextTick();
  const beforePublish = arm();
  ui.button("Add to note").props.onClick();
  const publish = takeCall(ui, "publish_sketch");
  await nextTick();
  disarm(beforePublish.generation);
  const strokes = decodeRuns(publish.args.svg);
  assert.deepEqual(strokes.map(stroke => stroke.map(point => point[2])), [[14, 44, 68], [40], [20], [56, 62], [30, 30], [30]]);
  assert.deepEqual(strokes[3].map(point => point.slice(0, 2)), [[850, 800], [950, 850]]);
  assert.deepEqual(strokes[0].map(point => point.slice(0, 2)), [[80, 200], [180, 250], [280, 300]]);
  publish.resolve({ asset: newAsset });
  await new Promise(setImmediate);
});

test("authoring shows titled, clickable Ink without presenting or rewriting the portable SVG path", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Diagram:\n");
  field.setSelectionRange(field.value.length, field.value.length);
  await ui.button("Add Ink").props.onClick();
  const label = ui.nodes().find(node => node.tag === "input" && node.props.maxlength === "120");
  assert.ok(label);
  label.props.onInput({ target: { value: "Network [layout]" } });
  await nextTick();
  ui.button("Add to note").props.onClick();
  assert.equal(ui.calls.length, 0);
  label.props.onInput({ target: { value: "Network layout" } });
  await nextTick();
  ui.button("Add to note").props.onClick();
  takeCall(ui, "publish_sketch").resolve({ asset: newAsset });
  await new Promise(setImmediate);

  const expected = "Diagram:\n" + sketchReference(newAsset, "Network layout");
  assert.equal(field.value, expected);
  assert.equal(field.style.display, "none");
  const embeds = ui.nodes().filter(node => node.props["aria-label"] === "Open ink: Network layout");
  assert.equal(embeds.length, 2);
  const authorLink = embeds.find(node => node.parent.props["aria-label"] === "Markdown with ink");
  assert.ok(authorLink);
  authorLink.props.onClick({ currentTarget: authorLink });
  await nextTick();
  const dialog = ui.nodes().find(node => node.props.role === "dialog" && node.props["aria-label"] === "Network layout");
  assert.ok(dialog);
  assert.equal(ui.calls.length, 0); // Newly written ink is already in this draft's cache.
  ui.button("Close").props.onClick();
  await nextTick();
  assert.equal(ui.focused, authorLink);
  const show = ui.nodes().find(node => node.tag === "input" && node.props.type === "checkbox");
  show.props.onChange({ target: { checked: true } });
  await nextTick();
  assert.equal(ui.nodes().filter(node => node.tag === "svg" && node.props["aria-label"] === "Network layout").length, 2);
  const raw = ui.button("Raw Markdown");
  await raw.props.onClick();
  assert.notEqual(field.style.display, "none");
  assert.equal(field.value, expected);
  assert.equal(ui.calls.length, 0);
});

test("reader expands Ink inline in a single serial read queue and retains byte-exact raw Markdown", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const picking = ui.button("Open Notebook").props.onClick();
  takeCall(ui, "choose_notebook").resolve({ session: "1", label: "Fake", paths: ["A.md"], diagnosticCount: 0 });
  await picking;
  const opening = ui.button("A.md").props.onClick();
  const source = "![Sketch](" + oldAsset + ")\n\n" + sketchReference(newAsset, "Flow chart");
  takeCall(ui, "read_note").resolve({ session: "1", path: "A.md", revision: "first", content: source });
  await opening;

  assert.ok(ui.button("Open ink: Ink"));
  assert.ok(ui.button("Open ink: Flow chart"));
  const show = ui.nodes().find(node => node.tag === "input" && node.props.type === "checkbox");
  show.props.onChange({ target: { checked: true } });
  await nextTick();
  const first = takeCall(ui, "read_sketch");
  assert.equal(first.args.asset, oldAsset);
  assert.equal(ui.calls.length, 0);
  first.resolve({ svg: ink });
  await new Promise(setImmediate);
  const second = takeCall(ui, "read_sketch");
  assert.equal(second.args.asset, newAsset);
  second.resolve({ svg: ink });
  await new Promise(setImmediate);

  assert.equal(ui.nodes().filter(node => node.props.class === "ink-image").length, 2);
  const switchMode = ui.button("Source");
  await switchMode.props.onClick({ currentTarget: switchMode });
  assert.ok(ui.nodes().some(node => node.tag === "pre" && node.text === source));
  assert.equal(ui.nodes().filter(node => node.props.class === "ink-image").length, 0);
});

test("ink paper and pointer starts use the same viewBox edges", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Add Ink").props.onClick();
  const svg = drawingSurface(ui, t);
  const paper = svg.children.find(node => node.tag === "rect");
  assert.equal(svg.props.viewBox, `0 0 ${WIDTH} ${HEIGHT}`);
  assert.equal(paper.props.width, WIDTH);
  assert.equal(paper.props.height, HEIGHT);

  const pen = { pointerType: "pen", button: 0, buttons: 1, pointerId: 1,
    pressure: .4, preventDefault() {} };
  for (const [clientX, clientY] of [[-1, 1], [1, -1], [WIDTH, 1], [1, HEIGHT]]) {
    svg.props.onPointerdown({ ...pen, clientX, clientY });
    assert.equal(svg.hasPointerCapture(1), false);
  }
  for (const [clientX, clientY] of [[1, 1], [WIDTH - 1, 1], [1, HEIGHT - 1], [WIDTH - 1, HEIGHT - 1]]) {
    const event = { ...pen, clientX, clientY };
    svg.props.onPointerdown(event);
    assert.equal(svg.hasPointerCapture(1), true);
    svg.props.onPointerup(event);
    assert.equal(svg.hasPointerCapture(1), false);
  }
  let stoppedDrag = false;
  svg.props.onDragstart({ preventDefault() { stoppedDrag = true; } });
  assert.equal(stoppedDrag, true);

  ui.button("Add to note").props.onClick();
  assert.deepEqual(decodeRuns(takeCall(ui, "publish_sketch").args.svg).map(stroke => stroke[0]),
    [[1, 1], [WIDTH - 1, 1], [1, HEIGHT - 1], [WIDTH - 1, HEIGHT - 1]].map(([x, y]) => sample(x, y, .4)));
});

test("captured DOM pen pauses outside and erases only the visible portions of the sweep", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Add Ink").props.onClick();
  const svg = drawingSurface(ui, t);
  const pen = { pointerType: "pen", button: 0, buttons: 1, pointerId: 1, clientY: 40,
    pressure: .4, preventDefault() {} };
  const dispatch = (phase, clientX, extra = {}) => svg.props["onPointer" + phase]({ ...pen, clientX, ...extra });
  dispatch("down", 200);
  dispatch("up", 200);
  dispatch("down", 10);
  dispatch("move", 20);
  dispatch("move", -2);
  assert.equal(svg.hasPointerCapture(1), true);
  dispatch("move", 390, { pressure: .7 });
  dispatch("up", 400, { pressure: .8 });

  // Sweep the two visible runs with the same excursion. The middle dot lies
  // on the imaginary bridge and must survive.
  ui.nodes().find(node => node.props["aria-keyshortcuts"] === "E").props.onClick();
  dispatch("down", 10);
  dispatch("move", 20);
  dispatch("move", -2);
  dispatch("move", 390);
  dispatch("up", 400);
  await nextTick();
  const paths = () => svg.children.filter(path => path.props.d);
  assert.deepEqual(paths().map(path => path.props.d), [strokePath([sample(200, 40, .4)])]);
  ui.button("Undo stroke").props.onClick();
  await nextTick();
  assert.equal(paths().length, 2);
  assert.ok(paths().every(path => /^url\(#.+\)$/.test(path.props["clip-path"])));
  ui.button("Add to note").props.onClick();
  assert.deepEqual(decodeRuns(takeCall(ui, "publish_sketch").args.svg), [
    [sample(200, 40, .4)],
    [sample(10, 40, .4), sample(20, 40, .4)],
    [sample(390, 40, .7), sample(400, 40, .8)],
  ]);
});

test("lifting inside does not restart a pen segment that left the paper", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Add Ink").props.onClick();
  const svg = drawingSurface(ui, t);
  const pen = { pointerType: "pen", button: 0, buttons: 1, pressure: .4,
    pointerId: 1, clientX: 10, clientY: 30, preventDefault() {} };
  svg.props.onPointerdown(pen);
  svg.props.onPointermove({ ...pen, clientX: -1 });
  svg.props.onPointerup({ ...pen, clientX: 300, pressure: 0, buttons: 0 });
  assert.equal(svg.hasPointerCapture(1), false);
  ui.button("Add to note").props.onClick();
  assert.deepEqual(decodeRuns(takeCall(ui, "publish_sketch").args.svg), [[sample(10, 30, .4)]]);
});

test("floating Ink keeps the same large opening size across caret positions", () => {
  const width = 1040;
  const height = 680;
  const high = startInkBox({ left: 110, top: 42, bottom: 63 }, width, height);
  const low = startInkBox({ left: 900, top: 320, bottom: 340 }, width, height);
  assert.equal(high.width, low.width);
  assert.equal(high.height, low.height);
  assert.ok(low.width > 760 && low.height > 560);
  assert.ok(low.x >= 12 && low.x + low.width <= width - 12);
  assert.ok(low.y >= 12 && low.y + low.height <= height - 12);
});

test("floating Ink moves, resizes and restores the same drawing surface and stroke history", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Original");
  field.getBoundingClientRect = () => ({ left: 110, top: 42, bottom: 63 });
  await ui.button("Add Ink").props.onClick();
  const panel = ui.focused;
  const svg = drawingSurface(ui, t);
  const header = ui.nodes().find(node => node.props.class === "floating-panel-header");
  const pointer = target => ({ currentTarget: target, target, pointerId: 3, button: 0,
    clientX: 150, clientY: 100, preventDefault() {} });

  const initial = { ...panel.props.style };
  header.props.onPointerdown(pointer(header));
  header.props.onPointermove({ ...pointer(header), clientX: 125, clientY: 70 });
  header.props.onPointerup(pointer(header));
  await nextTick();
  assert.notEqual(panel.props.style.left, initial.left);
  assert.notEqual(panel.props.style.top, initial.top);
  const resize = ui.nodes().find(node => node.props.tabindex === 0 && node.props["aria-label"]?.startsWith("Resize window"));
  resize.props.onPointerdown(pointer(resize));
  resize.props.onPointermove({ ...pointer(resize), clientX: 172, clientY: 116 });
  resize.props.onPointerup(pointer(resize));
  await nextTick();
  const windowed = { ...panel.props.style };
  assert.notEqual(windowed.width, initial.width);
  assert.notEqual(windowed.height, initial.height);

  const stroke = { ...pointer(svg), pointerType: "pen", buttons: 1, pressure: .4 };
  svg.props.onPointerdown(stroke);
  assert.equal(svg.hasPointerCapture(3), true);
  ui.button("Expand").props.onClick();
  await nextTick();
  assert.equal(svg.hasPointerCapture(3), false);
  assert.ok(svg.children.some(path => path.props.d?.startsWith("M")));
  assert.equal(panel.props.style.width, "1040px");
  assert.equal(svg, ui.nodes().find(node => node.props["aria-label"] === "Ink drawing surface"));
  ui.button("Undo stroke").props.onClick();
  await nextTick();
  assert.ok(!svg.children.some(path => path.props.d));
  ui.button("Restore").props.onClick();
  await nextTick();
  assert.deepEqual(panel.props.style, windowed);
  ui.button("Redo stroke").props.onClick();
  await nextTick();
  assert.ok(svg.children.some(path => path.props.d?.startsWith("M")));
});

test("Ink references preserve exact offsets and ignore code examples and untrusted paths", () => {
  const valid = sketchReference(oldAsset, "Handwritten plan ✎");
  const reference = "\u{1f989} " + valid;
  assert.equal(inkReferences(reference)[0]?.from, 3);
  assert.equal(inkReferences(reference)[0]?.to, reference.length);
  assert.ok(validInkTitle("План 日本語"));
  assert.equal(validInkTitle("𐐀".repeat(61)), false);
  for (const example of [
    "\\ " + valid.replace("!", "\\!"), "`" + valid + "`", "```md\n" + valid + "\n```",
    "~~~md\n" + valid + "\n" + valid, "    " + valid, "---\n" + valid + "\n---",
    valid.replace(oldAsset, "../" + oldAsset), valid.replace(oldAsset, "https://bad.invalid/" + oldAsset),
    valid.replace("Handwritten plan ✎", "bad [title]"),
  ]) assert.deepEqual(inkReferences(example), [], example);
});
