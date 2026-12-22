import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { bindingsFor, createPenButtonController, defaults, detectPenButtons, holdDelay, readPenPreferences } from "../src/pen-buttons.ts";
import { editableNote, mount, renderedText } from "./renderer-harness.mjs";

test("Ink Settings saves verified one- and two-button mappings for the native route", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const position = { x: 80, y: 80 };
  const ui = mount("Linux x86_64", false, svg => {
    svg.getScreenCTM = () => ({ a: 1, b: 0, c: 0, d: 1, e: 0, f: 0, inverse: () => ({}) });
    svg.getBoundingClientRect = () => ({ left: 0, top: 0, right: 500, bottom: 300 });
  });
  const originalDOMPoint = globalThis.DOMPoint;
  globalThis.DOMPoint = class {
    constructor(x, y) { Object.assign(this, { x, y }); }
    matrixTransform() { return this; }
  };
  const storage = new Map();
  Object.defineProperty(globalThis, "localStorage", { configurable: true, value: {
    setItem(key, value) { storage.set(key, value); },
    removeItem(key) { storage.delete(key); },
  } });
  t.after(() => {
    ui.unmount();
    globalThis.DOMPoint = originalDOMPoint;
    delete globalThis.localStorage;
  });

  const surface = label => ui.nodes().find(node => node.props["aria-label"] === label);
  function arm(mode) {
    const call = ui.calls.shift();
    assert.equal(call.command, "set_sketch_pen");
    assert.deepEqual(call.args.sideMode, mode);
    call.resolve();
    const receive = call.args.channel.onmessage;
    let sequence = 0;
    return (phase, data = {}) => receive({ phase, generation: call.args.generation, sequence: ++sequence, ...data });
  }
  function side(send, phase, button, contact = false, source = 1) {
    send("side", { event: { phase, button, source, contact, name: "Fictional pen", ...position } });
  }
  function pair(send, button, contact) {
    side(send, "down", button, contact);
    side(send, "up", button, contact);
  }

  await ui.button("Settings").props.onClick();
  const dialog = surface("RuneKnowledge Settings");
  ui.button("Detect buttons").props.onClick();
  await nextTick();
  const detect = arm({ mode: "detect" });
  surface("Pen button test area").ownerDocument.elementFromPoint = () => surface("Pen button test area");
  side(detect, "up", 3); // Orphan lift cannot advance detection.
  pair(detect, 3, false);
  side(detect, "down", 3, true);
  detect("reset"); // GTK left proximity before the tip or side lift.
  side(detect, "up", 3, true);
  await nextTick();
  assert.doesNotMatch(renderedText(dialog), /contact · press and release/);
  detect("down", { ...position, eraser: false, pressure: .4 });
  side(detect, "down", 3, true);
  detect("side", { event: { phase: "cancel" } }); // GTK invalidates the edge at tip lift.
  detect("up");
  detect("down", { ...position, eraser: false, pressure: .6 });
  side(detect, "up", 3, true);
  await nextTick();
  assert.doesNotMatch(renderedText(dialog), /contact · press and release/);
  pair(detect, 2, true); // Different codes for the first button's hover and contact.
  await nextTick();
  assert.match(renderedText(dialog), /Hover and contact reported different buttons/);
  pair(detect, 3, true);
  await nextTick();
  assert.equal(storage.has("runeknowledge.ink-buttons.v1"), false);
  side(detect, "down", 3);
  side(detect, "down", 2);
  detect("side", { event: { phase: "cancel" } });
  side(detect, "up", 3, false, 8); // A different source cannot clear the hold.
  side(detect, "up", 2);
  await nextTick();
  assert.equal(ui.button("Save one button").props.disabled, true);
  assert.equal(ui.button("Check another switch").props.disabled, true);
  ui.button("Save one button").props.onClick();
  ui.button("Check another switch").props.onClick();
  assert.equal(storage.size, 0);
  side(detect, "up", 3);
  await nextTick();
  assert.equal(ui.button("Save one button").props.disabled, false);
  ui.button("Check another switch").props.onClick();
  await nextTick();
  pair(detect, 3, false); // Collapsed driver mapping.
  await nextTick();
  assert.match(renderedText(dialog), /Separate bindings are unavailable/);
  assert.equal(ui.nodes().filter(node => node.tag === "fieldset").length, 0);
  assert.doesNotMatch(renderedText(dialog), /Save one button/);
  pair(detect, 2, false);
  pair(detect, 2, true);
  await nextTick();
  assert.equal(storage.has("runeknowledge.ink-buttons.v1"), false);
  side(detect, "down", 2, true);
  await nextTick();
  assert.equal(ui.button("Save two buttons").props.disabled, true);
  ui.button("Save two buttons").props.onClick();
  assert.equal(storage.size, 0);
  side(detect, "up", 2, true);
  await nextTick();
  ui.button("Save two buttons").props.onClick();
  await nextTick();
  assert.deepEqual(readPenPreferences(storage.get("runeknowledge.ink-buttons.v1")), {
    mapping: { name: "Fictional pen", buttons: [3, 2] }, bindings: defaults(),
  });
  for (const action of ["toggle-highlighter", "palette"]) {
    const options = ui.nodes().filter(node => node.tag === "option" && node.props.value === action);
    assert.equal(options.length, 4);
    assert.ok(options.every(option => !option.props.disabled));
  }
  ui.calls.shift().resolve(); // Detection disarms when verification finishes.
  dialog.props.onClose();
  await nextTick();
  assert.equal(ui.focused, ui.button("Settings"));

  await editableNote(ui, "Source");
  await ui.button("Add Ink").props.onClick();
  const svg = surface("Ink drawing surface");
  svg.ownerDocument.elementFromPoint = () => svg;
  const mode = { mode: "bound", source: 1, buttons: [3, 2] };
  let send = arm(mode);
  const tool = key => ui.nodes().find(node => node.props["aria-keyshortcuts"] === key);
  const paths = () => svg.children.filter(node => node.props.d).length;
  function stroke(eraser = false) {
    send("down", { ...position, eraser, pressure: .4 });
    send("up");
  }
  stroke();
  await nextTick();
  assert.equal(paths(), 1);
  pair(send, 3, false);
  await nextTick();
  assert.equal(paths(), 0);
  stroke();
  side(send, "down", 3);
  stroke(); // Contact forces temporary erase before the 350 ms hold timer.
  await nextTick();
  assert.equal(paths(), 0);
  assert.equal(tool("E").props["aria-pressed"], true);
  side(send, "up", 3);
  await nextTick();
  assert.equal(tool("D").props["aria-pressed"], true);
  assert.equal(paths(), 0); // Release did not Undo the erase.
  stroke();
  side(send, "down", 3);
  send("side", { event: { phase: "cancel" } });
  side(send, "up", 3);
  t.mock.timers.tick(holdDelay);
  await nextTick();
  assert.equal(tool("D").props["aria-pressed"], true);
  assert.equal(paths(), 1);
  side(send, "down", 3);
  t.mock.timers.tick(holdDelay);
  await nextTick();
  assert.equal(tool("E").props["aria-pressed"], true);
  send("side", { event: { phase: "cancel" } });
  side(send, "up", 3);
  await nextTick();
  assert.equal(tool("D").props["aria-pressed"], true);
  assert.equal(paths(), 1);
  stroke(true);
  await nextTick();
  assert.equal(paths(), 0);
  side(send, "down", 3);
  t.mock.timers.tick(holdDelay);
  await nextTick();
  assert.equal(tool("E").props["aria-pressed"], true);
  await ui.dispatch("blur");
  ui.calls.shift().resolve(); // Old native route is retired.
  side(send, "up", 3);
  assert.equal(tool("D").props["aria-pressed"], true);
  await ui.dispatch("focus");
  send = arm(mode);

  // Button 2 Tap uses the same tool and paint preferences as the rail.
  const width = () => ui.nodes().find(node => node.props.type === "range");
  const setWidth = value => width().props.onInput({ target: { value } });
  const pin = index => ui.nodes().find(node => node.props["aria-label"]?.startsWith(`Pinned color ${index},`));
  ui.button("Ballpoint").props.onClick();
  pin(2).props.onClick();
  setWidth(53);
  pair(send, 2, false);
  await nextTick();
  assert.equal(ui.button("Highlighter").props["aria-pressed"], true);
  pin(6).props.onClick();
  setWidth(180);
  pair(send, 2, false);
  await nextTick();
  assert.equal(ui.button("Ballpoint").props["aria-pressed"], true);
  assert.equal(width().props.value, 53);
  assert.equal(pin(2).props["aria-pressed"], true);
  pair(send, 2, false);
  await nextTick();
  assert.equal(width().props.value, 180);
  assert.equal(pin(6).props["aria-pressed"], true);

  // Button 2 Hold opens the production rail only after GTK acknowledges pause.
  const rail = surface("Ink tools");
  rail.parent.getBoundingClientRect = () => ({ left: 20, top: 10, height: 48 });
  const hex = () => ui.nodes().find(node => node.props.class === "ink-hex");
  side(send, "down", 2);
  send("side", { event: { phase: "move", x: 490, y: 290 } });
  t.mock.timers.tick(holdDelay);
  await nextTick();
  const pause = ui.calls.shift();
  assert.equal(pause.command, "set_sketch_pen");
  assert.equal(typeof pause.args.watchProximity.sequence, "number");
  assert.equal(hex(), undefined);
  side(send, "up", 2); // An in-flight release must neither tap nor close the palette.
  pause.resolve(true);
  await new Promise(setImmediate);
  assert.ok(hex());
  assert.equal(surface("Ink tools"), rail);
  assert.equal(ui.focused, rail);
  assert.deepEqual(rail.props.style, { left: "120px", top: "40px", maxWidth: "360px", maxHeight: "250px" });
  assert.equal(ui.button("Highlighter").props["aria-pressed"], true);
  send("reset");
  await new Promise(setImmediate);
  assert.equal(hex(), undefined);
  const retire = ui.calls.shift();
  assert.deepEqual(retire.args, { generation: pause.args.generation });
  retire.resolve();
  send = arm(mode);
  side(send, "up", 2);
  await nextTick();
  assert.equal(ui.button("Highlighter").props["aria-pressed"], true);

  const panel = ui.nodes().find(node => node.props["aria-label"] === "Ink editor");
  stroke();
  await nextTick();
  const unpublished = paths();
  assert.ok(unpublished);
  function escapeFromAdd() {
    const button = ui.button("Add to note");
    button.focus();
    assert.equal(ui.focused, button);
    let stopped = false;
    panel.props.onKeydown({
      key: "Escape", target: button, preventDefault() {}, stopPropagation() { stopped = true; },
    });
    assert.ok(stopped);
  }
  panel.props.onKeydown({ key: "p", target: rail, preventDefault() {} });
  const keyboardPause = ui.calls.shift();
  assert.deepEqual(Object.keys(keyboardPause.args), ["generation"]);
  escapeFromAdd();
  keyboardPause.resolve(true);
  await new Promise(setImmediate);
  assert.equal(hex(), undefined);
  assert.equal(ui.button("Add to note").isConnected, true);
  assert.equal(paths(), unpublished);
  send = arm(mode);

  panel.props.onKeydown({ key: "p", target: rail, preventDefault() {} });
  ui.calls.shift().resolve(true);
  await new Promise(setImmediate);
  assert.ok(hex());
  assert.equal(ui.focused, rail);
  escapeFromAdd();
  await new Promise(setImmediate);
  assert.equal(hex(), undefined);
  assert.equal(ui.button("Add to note").isConnected, true);
  assert.equal(paths(), unpublished);
  send = arm(mode);

  side(send, "down", 2);
  t.mock.timers.tick(holdDelay);
  const delayedPause = ui.calls.shift();
  side(send, "up", 2);
  delayedPause.resolve(false); // GTK saw ProximityOut, but its terminal notice is still in flight.
  await new Promise(setImmediate);
  send("reset");
  assert.equal(hex(), undefined);
  assert.equal(paths(), unpublished);
  ui.calls.shift().resolve();
  send = arm(mode);

  side(send, "down", 2);
  t.mock.timers.tick(holdDelay);
  const pendingPause = ui.calls.shift();
  send("reset");
  pendingPause.resolve(true); // GTK had already applied the pause when the pen left.
  await new Promise(setImmediate);
  assert.equal(hex(), undefined);
  ui.calls.shift().resolve();
  send = arm(mode);

  send("down", { ...position, eraser: false, pressure: .4 });
  send("reset"); // A missing tip lift must not leave an active native stroke.
  await nextTick();
  const pathData = () => svg.children.filter(node => node.props.d).map(node => node.props.d);
  const kept = pathData();
  const afterReset = paths();
  send("move", { x: 100, y: 100, pressure: .4 });
  await nextTick();
  assert.deepEqual(pathData(), kept);
  stroke();
  await nextTick();
  assert.equal(paths(), afterReset + 1);

  await ui.button("Settings").props.onClick();
  ui.calls.shift().resolve();
  const setAction = (slot, gesture, value) => {
    const selects = ui.nodes().filter(node => node.tag === "select" && node.parent.parent.tag === "fieldset");
    selects[2 * slot + gesture].props.onChange({ target: { value } });
  };
  setAction(0, 0, "none");
  setAction(0, 1, "none");
  setAction(1, 1, "none");
  dialog.props.onClose();
  await nextTick();
  send = arm({ ...mode, buttons: [2] });
  pair(send, 2, false);
  await nextTick();
  assert.equal(ui.button("Ballpoint").props["aria-pressed"], true);

  await ui.button("Settings").props.onClick();
  ui.calls.shift().resolve();
  setAction(1, 0, "none");
  dialog.props.onClose();
  await nextTick();
  arm(undefined);

  await ui.button("Settings").props.onClick();
  ui.calls.shift().resolve();
  ui.button("Restore default bindings").props.onClick();
  assert.deepEqual(readPenPreferences(storage.get("runeknowledge.ink-buttons.v1")).bindings, defaults());
  dialog.props.onClose();
  await nextTick();
  send = arm(mode);
  send("side", { event: { phase: "unavailable" } });
  await nextTick();
  arm(undefined); // Native tip input remains armed after bindings become unavailable.
  await ui.button("Settings").props.onClick();
  ui.calls.shift().resolve();
  assert.match(renderedText(surface("RuneKnowledge Settings")), /Verify a side button in hover and contact/);
  ui.button("Clear pen and bindings").props.onClick();
  assert.equal(storage.has("runeknowledge.ink-buttons.v1"), false);
  ui.button("Detect buttons").props.onClick();
  await nextTick();
  const singleDialog = surface("RuneKnowledge Settings");
  const single = arm({ mode: "detect" });
  surface("Pen button test area").ownerDocument.elementFromPoint = () => surface("Pen button test area");
  single("down", { ...position, eraser: true, pressure: .4 });
  single("up");
  await nextTick();
  assert.match(renderedText(singleDialog), /Native eraser observed/);
  assert.doesNotMatch(renderedText(singleDialog), /Save one button/);
  pair(single, 3, false);
  await nextTick();
  assert.doesNotMatch(renderedText(singleDialog), /Save one button/);
  pair(single, 3, true);
  side(single, "down", 3, true);
  await nextTick();
  assert.equal(storage.has("runeknowledge.ink-buttons.v1"), false);
  assert.equal(ui.button("Save one button").props.disabled, true);
  side(single, "up", 3, true);
  await nextTick();
  const saveVerified = ui.button("Save one button");
  assert.equal(saveVerified.props.disabled, false);
  // The tip went down outside the test area, so GTK reports the side press
  // without a tracked tip contact or a normal side-button down edge.
  single("side", { event: { phase: "ambiguous_contact", ...position } });
  saveVerified.props.onClick(); // The stale Save handler must fail before rerender.
  assert.equal(storage.has("runeknowledge.ink-buttons.v1"), false);
  await nextTick();
  assert.doesNotMatch(renderedText(singleDialog), /Save one button/);
  assert.match(renderedText(singleDialog), /Pen tip contact could not be verified/);
  ui.calls.shift().resolve(); // Detection disarms while the switch is still held.
  side(single, "up", 3, true);
  ui.button("Detect buttons").props.onClick();
  await nextTick();
  const retry = arm({ mode: "detect" });
  assert.doesNotMatch(renderedText(singleDialog), /Save one button/);
  pair(retry, 3, false);
  pair(retry, 3, true);
  await nextTick();
  ui.button("Save one button").props.onClick();
  await nextTick();
  assert.equal(ui.nodes().filter(node => node.tag === "legend" && renderedText(node).includes("GTK")).length, 1);
  assert.match(renderedText(singleDialog), /Second customizable button: Not detected/);
  assert.equal(JSON.parse(storage.get("runeknowledge.ink-buttons.v1")).version, 3);
  assert.deepEqual(readPenPreferences(storage.get("runeknowledge.ink-buttons.v1")), {
    mapping: { name: "Fictional pen", buttons: [3] }, bindings: defaults(1),
  });
  ui.calls.shift().resolve();
  singleDialog.props.onClose();
  await nextTick();
  send = arm({ ...mode, buttons: [3] });
  svg.ownerDocument.elementFromPoint = () => svg;
  assert.equal(ui.button("Ballpoint").props["aria-pressed"], true);
  pair(send, 2, false); // Even a stray unregistered edge cannot trigger the slot.
  side(send, "down", 3, false, 8);
  side(send, "up", 3, false, 8);
  await nextTick();
  assert.equal(ui.button("Ballpoint").props["aria-pressed"], true);
  pair(send, 3, false);
  await nextTick();
  assert.equal(ui.button("Highlighter").props["aria-pressed"], true);
  side(send, "down", 3);
  t.mock.timers.tick(holdDelay);
  const singlePause = ui.calls.shift();
  side(send, "up", 3);
  singlePause.resolve(true);
  await new Promise(setImmediate);
  assert.ok(hex());
  assert.equal(ui.button("Highlighter").props["aria-pressed"], true);
  send("reset");
  await new Promise(setImmediate);
  assert.equal(hex(), undefined);
  ui.calls.shift().resolve();
  send = arm({ ...mode, buttons: [3] });
  const beforeErase = paths();
  stroke();
  await nextTick();
  assert.equal(paths(), beforeErase + 1);
  stroke(true);
  await nextTick();
  assert.ok(paths() < beforeErase + 1);
  assert.equal(ui.button("Highlighter").props["aria-pressed"], true);
});

test("detection requires complete non-overlapping edges from the same source and tool name", () => {
  const detection = detectPenButtons();
  const edge = (phase, overrides = {}) => detection.receive({
    phase, button: 3, source: 1, name: "Pen", contact: false, x: 20, y: 20, ...overrides,
  });
  edge("down");
  edge("down", { button: 2 });
  edge("up", { button: 2 });
  assert.equal(edge("up"), undefined);
  edge("down");
  assert.equal(edge("up", { name: "Other pen" }), "source");
  assert.equal(edge("up"), undefined);
  edge("down");
  assert.equal(edge("up"), 1);
  edge("down", { contact: true, source: 2 });
  assert.equal(edge("up", { contact: true, source: 2 }), "source");
  assert.equal(detection.verified(), undefined);
  edge("down", { contact: true });
  assert.equal(edge("up", { contact: true }), 2);
  assert.deepEqual(detection.verified(), { name: "Pen", source: 1, buttons: [3] });
});

test("legacy preferences infer custom actions by matching pen name and GTK button", () => {
  const mapping = { name: "Pen", buttons: [3, 2] };
  const bindings = defaults();
  bindings[0].hold = "none";
  bindings[1].tap = "palette";
  const saved = readPenPreferences(JSON.stringify({ version: 1, mapping, bindings }));
  assert.deepEqual(saved, { mapping, bindings: [
    { ...bindings[0], custom: ["hold"] }, { ...bindings[1], custom: ["tap"] },
  ] });
  assert.deepEqual(readPenPreferences(JSON.stringify({ version: 2, mapping, bindings })), saved);
  assert.deepEqual(bindingsFor({ ...mapping, buttons: [3] }, saved), [
    { tap: "toggle-highlighter", hold: "none", custom: ["hold"] },
  ]);
  assert.deepEqual(bindingsFor({ ...mapping, buttons: [2, 3] }, saved), [
    { tap: "palette", hold: "temporary-erase", custom: ["tap"] },
    { tap: "toggle-highlighter", hold: "none", custom: ["hold"] },
  ]);
  assert.deepEqual(bindingsFor({ name: "Other pen", buttons: [3] }, saved), defaults(1));
  for (const [version, buttons, entries] of [
    [1, [3], defaults(1)], [2, [], []], [2, [3], defaults()], [2, [3, 3], defaults()],
    [2, [1], defaults(1)], [2, [3], [{ tap: "temporary-erase", hold: "palette" }]],
  ]) {
    assert.equal(readPenPreferences(JSON.stringify({ version, mapping: { ...mapping, buttons }, bindings: entries })), undefined);
  }
});

test("explicit overrides survive a mapping where their action is the default", () => {
  const one = { name: "Pen", buttons: [3] };
  const two = { ...one, buttons: [3, 2] };
  const custom = { tap: "undo", hold: "palette", custom: ["tap", "hold"] };
  const bindings = bindingsFor(two, { mapping: one, bindings: [custom] });
  assert.deepEqual(bindings, [custom, defaults()[1]]);
  const saved = readPenPreferences(JSON.stringify({ version: 3, mapping: two, bindings }));
  assert.deepEqual(bindingsFor(one, saved), [custom]);
  assert.deepEqual(bindingsFor({ ...two, buttons: [2, 3] }, saved), [defaults()[0], custom]);
  assert.deepEqual(bindingsFor({ ...one, buttons: [4] }, saved), defaults(1));
  assert.deepEqual(bindingsFor({ ...one, source: 2 }, {
    ...saved, mapping: { ...two, source: 1 },
  }), defaults(1));
});

test("pen-button Hold fires once, and independent temporary erase scopes survive the other release", t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const actions = [];
  const controller = createPenButtonController({
    undo: () => actions.push("undo"),
    temporaryErase: active => actions.push(active),
    toggleHighlighter: () => actions.push("highlighter"),
    openPalette: point => actions.push(point),
  });
  const point = { x: 20, y: 20 };
  const later = { x: 30, y: 40 };
  const [first, second] = defaults();
  controller.down(0, first, point);
  controller.down(1, second, point);
  controller.move(later);
  t.mock.timers.tick(holdDelay);
  controller.up(1, later);
  controller.down(1, first, later);
  controller.beforeTip();
  controller.up(0, later);
  assert.deepEqual(actions, [true, later]);
  controller.cancel();
  controller.up(1, later);
  t.mock.timers.tick(holdDelay);
  assert.deepEqual(actions, [true, later, false]);
});
