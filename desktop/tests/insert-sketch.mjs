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

function drawingSurface(ui, t) {
  const svg = ui.nodes().find(node => node.tag === "svg" && node.props["aria-label"] === "Sketch drawing surface");
  svg.getScreenCTM = () => ({ inverse: () => ({}) });
  const originalDOMPoint = globalThis.DOMPoint;
  globalThis.DOMPoint = class {
    constructor(x, y) { this.x = x; this.y = y; }
    matrixTransform() { return this; }
  };
  t.after(() => { globalThis.DOMPoint = originalDOMPoint; });
  return svg;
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
  assert.deepEqual(sketchAt("\\\\" + reference, range(2, 2 + reference.length)),
    { from: 2, to: 2 + reference.length, asset: oldAsset });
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

test("confirmed close cancellation preserves unfinished ink for publication", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Original");
  field.setSelectionRange(3, 3, "none");
  await ui.button("Insert Sketch").props.onClick();
  const panel = ui.focused;
  const svg = drawingSurface(ui, t);
  const pen = { pointerType: "pen", pointerId: 1, button: 0, buttons: 1,
    clientX: 10, clientY: 20, pressure: 0.4, preventDefault() {} };
  svg.props.onPointerdown(pen);
  svg.props.onPointermove({ ...pen, clientX: 20, clientY: 25, pressure: 0.6 });
  svg.props.onPointerup({ ...pen, clientX: 20, clientY: 25, pressure: 0.6 });

  const closing = ui.requestClose();
  const validation = takeCall(ui, "close_with_drafts");
  const publish = ui.button("Publish sketch");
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
  assert.deepEqual(publication.args, { session: "1", path: "A.md", revision: "first", svg: ink });
  publication.resolve({ asset: newAsset });
  await new Promise(setImmediate);
  assert.equal(field.value, "Ori" + sketchReference(newAsset) + "ginal");
  assert.equal(ui.calls.length, 0);
});

test("mouse-classified input gets a hint in Pen only and inks after selecting fixed-width mode", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Insert Sketch").props.onClick();
  const svg = drawingSurface(ui, t);
  const input = ui.nodes().find(node => node.tag === "select" && node.props.value === "pen");
  const status = svg.parent.children.slice(svg.parent.children.indexOf(svg) + 1)
    .find(node => node.props.role === "status");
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
  assert.ok(!status.children.some(node => node.tag === "p"));
  svg.props.onPointerdown(press);
  assert.equal(svg.hasPointerCapture(1), true);
  svg.props.onPointerup(release);
  ui.button("Publish sketch").props.onClick();
  assert.equal(takeCall(ui, "publish_sketch").args.svg,
    encode([[sample(10, 20, null), sample(20, 25, null)]]));
});

for (const interruption of ["panel departure", "window blur"]) {
  test(`a DOM stroke ends on ${interruption} and can be undone once`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const field = await editableNote(ui, "Original");
    await ui.button("Insert Sketch").props.onClick();
    const svg = drawingSurface(ui, t);
    const press = { pointerType: "pen", button: 0, buttons: 1, pointerId: 1,
      clientX: 10, clientY: 20, pressure: 0.4, preventDefault() {} };
    const paths = () => svg.children.map(path => path.props.d).filter(Boolean);
    svg.props.onPointerdown(press);
    svg.props.onPointermove({ ...press, clientX: 20 });
    await nextTick();
    const visible = paths();
    assert.equal(visible.length, 1);
    if (interruption === "panel departure") field.focus();
    else await ui.dispatch("blur");
    assert.equal(svg.hasPointerCapture(1), false);
    svg.props.onPointermove({ ...press, clientX: 70 });
    svg.props.onPointerup({ ...press, clientX: 80 });
    await nextTick();
    assert.deepEqual(paths(), visible);
    const undo = ui.button("Undo stroke");
    assert.equal(undo.props.disabled, false);
    undo.props.onClick();
    await nextTick();
    assert.deepEqual(paths(), []);
    assert.equal(undo.props.disabled, true);

    await ui.dispatch("focus");
    svg.parent.focus();
    const fresh = { ...press, clientX: 90 };
    svg.props.onPointerdown(fresh);
    svg.props.onPointerup(fresh);
    await nextTick();
    assert.equal(paths().length, 1);
  });
}

test("sketch tool shortcuts update the pressed tool without moving focus or publishing ink", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Original");
  await ui.button("Insert Sketch").props.onClick();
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

test("publish with a moved anchor explains how to reopen without calling native code", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "Original");
  field.setSelectionRange(3, 3, "none");
  await ui.button("Insert Sketch").props.onClick();
  // Some selection changes are only discovered by the publish preflight.
  field.setSelectionRange(1, 2, "backward");
  ui.button("Publish sketch").props.onClick();
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.equal(field.value, "Original");
  assert.equal(ui.button("Publish sketch").props["aria-disabled"], true);
  assert.ok(ui.nodes().some(node => /anchor changed.*Cancel the sketch.*open it again/.test(node.text)));
});

test("focus preflight and native busy feedback leave the ink available for a safe retry", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const source = sketchReference(oldAsset);
  const field = await editableNote(ui, source);
  field.setSelectionRange(12, 12, "none");
  const opening = ui.button("Insert Sketch").props.onClick();
  await nextTick();
  takeCall(ui, "read_sketch").resolve({ svg: ink });
  await opening;
  await nextTick();
  const svg = ui.nodes().find(node => node.props["aria-label"] === "Sketch drawing surface");
  const panel = ui.nodes().find(node => node.props["aria-label"] === "Sketch editor");
  const status = panel.children.find(node => node.props["aria-label"] === "Sketch note status");
  assert.ok(ui.nodes().indexOf(status) > ui.nodes().indexOf(svg));
  const publish = ui.button("Publish sketch");
  const publishClick = () => publish.props.onClick({ currentTarget: publish });

  const document = field.ownerDocument;
  document.hasFocus = () => false;
  publishClick();
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.match(status.children[0].text, /Focus the sketch editor.*Publish sketch again/);

  document.hasFocus = () => true;
  publishClick();
  const busy = takeCall(ui, "publish_sketch");
  await nextTick();
  assert.equal(status.children[0].text, "Publishing sketch…");
  let attempt = busy;
  for (const code of ["sketch_busy", "picker_busy"]) {
    attempt.reject(code);
    await new Promise(setImmediate);
    assert.equal(status.children[0].text, "Sketch publication is busy. Wait a moment, then choose Publish sketch again.");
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
    await ui.button("Insert Sketch").props.onClick();
    const panel = ui.focused;
    const status = panel.children.find(node => node.props["aria-label"] === "Sketch note status");
    const publish = ui.button("Publish sketch");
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
      : /Cancel the sketch and open it again at the intended insertion point/);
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
  assert.ok(ui.nodes().some(node => /Check the note’s folder for a new rkn-sketch-\*\.svg before trying again/.test(node.text)));
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Sketch reference for A.md"));
});

for (const race of ["selection", "text changed and undone", "IME", "explicit Save", "focus moved", "close cancelled"]) {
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
    assert.equal(ui.nodes().find(node => node.props["aria-label"] === "Sketch reference for A.md")?.props.value,
      sketchReference(newAsset));
    assert.ok(ui.nodes().some(node => /Sketch published\. Copy the reference shown/.test(node.text)));
    assert.equal(ui.button("Publish sketch").props["aria-disabled"], true);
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
  const insert = right.parent.parent.parent.children[0].children.find(node => node.text === "Insert Sketch");
  await insert.props.onClick();
  ui.button("Publish sketch").props.onClick();
  const pending = takeCall(ui, "publish_sketch");
  await ui.button("Close split").props.onClick();
  left.focus();
  editInput(left, "insertText", "Left draft", 10);
  await nextTick();
  pending.reject("sketch_publication_uncertain");
  await new Promise(setImmediate);
  const notices = ui.nodes().find(node => node.props["aria-label"] === "Sketch publication notices");
  assert.match(ui.nodes().find(node => notices.contains(node) && node.props.role === "status")?.text,
    /B\.md in Fictional Notebook.*Check the note’s folder/);
  assert.equal(left.value, "Left draft");
  assert.equal(left.selectionStart, 10);
  assert.equal(ui.focused, left);
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Sketch reference for B.md"));
  assert.equal(ui.calls.length, 0);
});

test("a late malformed publish reply keeps its Notebook label after editor close and replacement", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "Original");
  await ui.button("Insert Sketch").props.onClick();
  ui.button("Publish sketch").props.onClick();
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
  const notices = ui.nodes().find(node => node.props["aria-label"] === "Sketch publication notices");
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
  const insert = field => field.parent.parent.parent.children[0].children.find(node => node.text === "Insert Sketch");
  const canvas = () => ui.nodes().filter(node => node.props["aria-label"] === "Sketch drawing surface").at(-1);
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

  // Native reentry can start while keyboard focus is still on the source.
  assert.equal(ui.focused, left);
  initial.send("down", point(140, 80, 0.4));
  await nextTick();
  const ink = () => svg.children.map(path => path.props.d).filter(Boolean);
  const beforeDeparture = ink();
  assert.equal(beforeDeparture.length, 1);
  right.focus();
  initial.send("move", point(300, 80, 1));
  initial.send("up");
  await ui.frame();
  assert.deepEqual(ink(), beforeDeparture);
  assert.equal(ui.calls.length, 0);
  const undo = ui.button("Undo stroke");
  undo.props.onClick();
  await nextTick();
  assert.deepEqual(ink(), []);
  assert.equal(undo.props.disabled, true);
  initial.send("down", point(150, 80, 0.5));
  initial.send("up");
  await nextTick();
  assert.equal(ink().length, 1);
  undo.props.onClick();
  await nextTick();

  // Layout can shift before a refresh frame or a scroll/resize event.
  offset = 12;
  initial.send("down", point(20, 40, 1));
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
  returned.send("cancel");
  returned.send("move", point(90, 100, 1));
  returned.send("down", point(100, 100, 0.7));
  returned.send("move", point(110, 105, 0.8));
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
  ui.button("Publish sketch").props.onClick();
  const publish = takeCall(ui, "publish_sketch");
  await nextTick();
  disarm(beforePublish.generation);
  const strokes = decode(publish.args.svg);
  assert.deepEqual(strokes.map(stroke => stroke.map(point => point[2])), [[14, 44, 68], [40], [20], [56, 62], [30]]);
  assert.deepEqual(strokes[3].map(point => point.slice(0, 2)), [[850, 800], [950, 850]]);
  assert.deepEqual(strokes[0].map(point => point.slice(0, 2)), [[80, 200], [180, 250], [280, 300]]);
  publish.resolve({ asset: newAsset });
  await new Promise(setImmediate);
});
