import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { decode, encode, MAX_BYTES, MAX_POINTS, MAX_TOTAL_POINTS, sample, Sketch, toolFor } from "../src/sketch-ink.ts";
import { isSketchAsset, sketchAt, sketchReference } from "../src/sketch-reference.ts";
import { editInput, editableNote, editorKey, mount, splitChoice } from "./renderer-harness.mjs";

const oldAsset = "rkn-sketch-" + "a".repeat(32) + ".svg";
const newAsset = "rkn-sketch-" + "b".repeat(32) + ".svg";
const ink = encode([[sample(10, 20, 0.4), sample(20, 25, 0.6)]]);
const range = (start, end = start) => ({ start, end, direction: "none", scroll: 0 });

function takeCall(ui, command) {
  const call = ui.calls.shift();
  assert.equal(call?.command, command);
  return call;
}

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
  assert.equal(sketchAt(reference.replace("[Sketch]", "[An alternate label]"), range(4)), undefined);
  assert.equal(sketchAt("\\" + reference, range(3)), undefined);
});

test("sketch gesture history preserves an interrupted stroke and groups an eraser sweep", () => {
  assert.equal(toolFor({ button: 5, buttons: 32, pointerType: "pen" }, "pen", "draw"), "erase");
  assert.equal(toolFor({ button: 0, buttons: 1, pointerType: "mouse" }, "pen", "draw"), null);
  assert.equal(toolFor({ button: 0, buttons: 1, pointerType: "mouse" }, "mouse", "draw"), "draw");
  const sketch = new Sketch();
  assert.ok(sketch.begin(1, "draw", sample(10, 20, 0)));
  sketch.move(1, sample(20, 25, 0));
  assert.ok(sketch.finish(1));
  assert.equal(sketch.strokes[0].length, 2);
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
  field.setSelectionRange(7, 7, "none");
  await ui.button("Insert Sketch").props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.focused.props["aria-label"], "Sketch editor");
  ui.button("Cancel sketch").props.onClick();
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.equal(field.value, source);
  assert.equal(ui.focused, field);
  await ui.button("Insert Sketch").props.onClick();
  const svg = ui.nodes().find(node => node.tag === "svg" && node.props["aria-label"] === "Sketch drawing surface");
  svg.getScreenCTM = () => ({ inverse: () => ({}) });
  const originalDOMPoint = globalThis.DOMPoint;
  globalThis.DOMPoint = class {
    constructor(x, y) { this.x = x; this.y = y; }
    matrixTransform() { return this; }
  };
  t.after(() => { globalThis.DOMPoint = originalDOMPoint; });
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
  ui.button("Publish sketch").props.onClick();
  const call = takeCall(ui, "publish_sketch");
  assert.deepEqual(call.args, { session: "1", path: "A.md", revision: "first", svg: ink });
  call.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  const inserted = "before " + sketchReference(newAsset) + "after";
  assert.equal(field.value, inserted);
  assert.equal(ui.calls.length, 0);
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

test("reopening reads the addressed asset and replaces only the exact selected reference", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const reference = sketchReference(oldAsset);
  const source = reference + "\n" + reference;
  const field = await editableNote(ui, source);
  field.setSelectionRange(reference.length + 1, source.length, "backward");
  const opening = ui.button("Insert Sketch").props.onClick();
  await nextTick();
  const read = takeCall(ui, "read_sketch");
  assert.deepEqual(read.args, { session: "1", path: "A.md", revision: "first", asset: oldAsset });
  read.resolve({ svg: ink });
  await opening;
  await nextTick();
  const svg = ui.nodes().find(node => node.props["aria-label"] === "Sketch drawing surface");
  assert.ok(svg.children.some(path => path.props.d?.startsWith("M")));
  ui.button("Publish sketch").props.onClick();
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

test("invalid SVG, invalid asset replies, and canceled reads leave the source untouched", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const source = sketchReference(oldAsset);
  const field = await editableNote(ui, source);
  field.setSelectionRange(12, 12, "none");
  let opening = ui.button("Insert Sketch").props.onClick();
  await nextTick();
  takeCall(ui, "read_sketch").resolve({ svg: ink + "<script/>" });
  await opening;
  assert.ok(!ui.nodes().some(node => node.tag === "svg"));
  assert.ok(ui.nodes().some(node => node.text === "Could not open this sketch for the current note revision."));
  ui.button("Cancel sketch").props.onClick();
  await nextTick();

  opening = ui.button("Insert Sketch").props.onClick();
  await nextTick();
  const canceled = takeCall(ui, "read_sketch");
  ui.button("Cancel sketch").props.onClick();
  canceled.resolve({ svg: ink });
  await opening;
  assert.ok(!ui.nodes().some(node => node.tag === "svg"));
  assert.equal(ui.calls.length, 0);
  assert.equal(field.value, source);
  assert.equal(field.selectionStart, 12);

  const unsafe = sketchReference("../" + oldAsset);
  editInput(field, "insertText", unsafe, 9);
  await nextTick();
  await ui.button("Insert Sketch").props.onClick();
  assert.equal(ui.calls.length, 0);
  ui.button("Publish sketch").props.onClick();
  takeCall(ui, "publish_sketch").resolve({ asset: "../" + newAsset });
  await new Promise(setImmediate);
  assert.equal(field.value, unsafe);
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Sketch reference for A.md"));
});

for (const race of ["selection", "text changed and undone", "IME", "explicit Save", "focus moved"]) {
  test(`late publication preserves the source after ${race}`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const field = await editableNote(ui, "Original");
    field.setSelectionRange(3, 3, "none");
    await ui.button("Insert Sketch").props.onClick();
    ui.button("Publish sketch").props.onClick();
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
    if (race === "explicit Save") {
      const saving = ui.button("Save").props.onClick();
      takeCall(ui, "save_note").resolve({ session: "1", path: "A.md", revision: "first", outcome: "stale" });
      await saving;
    }
    const before = [field.value, field.selectionStart, field.selectionEnd, field.selectionDirection, ui.focused];
    pending.resolve({ asset: newAsset });
    await new Promise(setImmediate);
    assert.deepEqual([field.value, field.selectionStart, field.selectionEnd, field.selectionDirection, ui.focused], before);
    assert.equal(ui.nodes().find(node => node.props["aria-label"] === "Sketch reference for A.md")?.props.value,
      sketchReference(newAsset));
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
  const insert = editor.children[0].children.find(node => node.text === "Insert Sketch");
  right.setSelectionRange(0, 0, "none");
  await insert.props.onClick();
  ui.button("Publish sketch").props.onClick();
  const first = takeCall(ui, "publish_sketch");
  assert.deepEqual(first.args, { session: "1", path: "B.md", revision: "right", svg: encode([]) });
  first.resolve({ asset: oldAsset });
  await new Promise(setImmediate);
  assert.equal(right.value, sketchReference(oldAsset) + "Same");
  assert.equal(left.value, "Same");

  await insert.props.onClick();
  ui.button("Publish sketch").props.onClick();
  const second = takeCall(ui, "publish_sketch");
  await ui.button("Close split").props.onClick();
  second.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  assert.equal(left.value, "Same");
  assert.equal(ui.nodes().find(node => node.props["aria-label"] === "Sketch reference for B.md")?.props.value,
    sketchReference(newAsset));
});
