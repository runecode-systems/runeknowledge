import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { nextTick } from "vue";
import { loadPreferences } from "../src/ink-preferences.ts";
import { INK_COLOR, MAX_BYTES, MAX_POINTS, MAX_TOTAL_POINTS, Sketch, pathOf } from "../src/sketch-ink.ts";
import { decode, encode } from "../src/sketch-svg.ts";
import { editableNote, mount } from "./renderer-harness.mjs";

const legacySvg = readFileSync(new URL("./fixtures/everyday-ink/legacy.svg", import.meta.url), "utf8");
const mixed = readFileSync(new URL("./fixtures/everyday-ink/mixed.svg", import.meta.url), "utf8");

test("the shared Rust and renderer fixture has ordered, self-contained paint and separated runs", () => {
  const [highlight, secondPass, legacy, fountain] = decode(mixed);
  assert.equal(encode([legacy, fountain, highlight, secondPass]), mixed);
  assert.deepEqual(decode(legacySvg), [legacy]);
  assert.equal(encode([legacy]), legacySvg);
  assert.deepEqual(highlight.slice(0, 3), ["#f5c744", 180, 32]);
  assert.equal(highlight[3].length, 2);
  assert.equal(fountain[3][0][0][2], 987);
  assert.equal((mixed.match(/opacity="0.32"/g) ?? []).length, 2);
  for (const [from, to] of [
    ['fill="#f5c744"', 'fill="url(https://example.invalid/paint)"'],
    ['opacity="0.32"', 'opacity="0.31"'],
    ["500,600,180", "500,600,181"],
    ['"#f5c744",180,32', '"#F5C744",180,32'],
    ["9600,6000,987", "9601,6000,987"],
    ["9600,6000,987", "9600,6000,988"],
    ["M41.000 60.000", "M42.000 60.000"],
    ['width="960"', 'width="961"'],
    ['clipPathUnits="userSpaceOnUse"', 'clipPathUnits="objectBoundingBox"'],
    [' clip-path="url(#runeknowledge-ink-paper)"', ''],
    ['url(#runeknowledge-ink-paper)', 'url(https://example.invalid/ink.svg#paper)'],
    ["<path", '<path onclick="run()"'],
  ]) {
    assert.ok(mixed.includes(from));
    assert.throws(() => decode(mixed.replace(from, to)));
  }
  const wide = Array.from({ length: MAX_TOTAL_POINTS / MAX_POINTS }, () => [
    "#2357b5", 400, 100, [Array.from({ length: MAX_POINTS }, (_, i) => [9600 - i % 2, 6000, 987])],
  ]);
  const largest = encode(wide);
  assert.ok(largest.length < MAX_BYTES);
  assert.deepEqual(decode(largest), wide);
  assert.throws(() => decode(encode([...wide, highlight])));
});

test("erasing a re-entry run leaves the other run and Undo restores the full contact", () => {
  const [highlight] = decode(mixed);
  const sketch = new Sketch([highlight]);
  sketch.begin(1, "erase", [500, 600, 30]);
  sketch.finish(1);
  assert.deepEqual(sketch.strokes, [["#f5c744", 180, 32, [[[6300, 600, 180]]]]]);
  sketch.undo();
  assert.deepEqual(sketch.strokes, [highlight]);
});

test("stored Ink preferences validate each recipe and preserve pin order and distinct recents", () => {
  const pins = ["#ffffff", "#f5c744", "#000000", "#2357b5", "#7544a8", "#237753"];
  const saved = { tool: "Highlighter", pen: "Ballpoint", pins, recents: ["#000000", "#000000", "bad"],
    styles: { Ballpoint: { color: "#2357b5", width: 53 }, Fountain: { color: "#2357b5", width: -1 } } };
  const restored = loadPreferences({ getItem: () => JSON.stringify(saved) });
  assert.equal(restored.tool, "Highlighter");
  assert.equal(restored.pen, "Ballpoint");
  assert.deepEqual(restored.styles.Ballpoint, saved.styles.Ballpoint);
  assert.deepEqual(restored.styles.Fountain, { color: "#182525", width: 30 });
  assert.deepEqual(restored.pins, pins);
  assert.deepEqual(restored.recents, ["#000000"]);
  assert.equal(loadPreferences({ getItem: () => "[" }).tool, "Fountain");
});

test("the production rail recalls pen paint in one tap and records only completed contacts", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const originalDOMPoint = globalThis.DOMPoint;
  globalThis.DOMPoint = class {
    constructor(x, y) { this.x = x; this.y = y; }
    matrixTransform() { return this; }
  };
  t.after(() => { globalThis.DOMPoint = originalDOMPoint; });
  await editableNote(ui, "Field notes");
  await ui.button("Add Ink").props.onClick();
  const byLabel = label => ui.nodes().find(node => node.props["aria-label"] === label);
  const svg = byLabel("Ink drawing surface");
  svg.getScreenCTM = () => ({ inverse: () => ({}) });
  const width = () => ui.nodes().find(node => node.props.type === "range");
  const hex = () => ui.nodes().find(node => node.props.class === "ink-hex");
  async function togglePalette() {
    ui.nodes().find(node => node.tag === "summary" && node.parent.props.class === "ink-palette")
      .props.onClick({ preventDefault() {} });
    await nextTick();
  }
  const set = (input, value) => input.props.onInput({ target: { value } });
  const send = (phase, clientX, pressure, clientY = 100) => svg.props["onPointer" + phase]({
    pointerType: "pen", pointerId: 1, button: 0, buttons: 1, clientX, clientY, pressure, preventDefault() {},
  });
  const paths = () => svg.children.filter(node => node.props.d);
  const preview = () => ui.nodes().find(node => node.props.class === "ink-stroke-sample");

  assert.equal(ui.button("Fountain").props["aria-pressed"], true);
  await togglePalette();
  const inputMode = ui.nodes().find(node => node.tag === "select" && node.props.value === "pen");
  const samplePath = end => pathOf([INK_COLOR, 30, 100, [[[260, 310, end], [580, 240, 30], [940, 280, 30], [1340, 210, end]]]]);
  assert.equal(preview().children[0].children[0].props.d, samplePath(15));
  inputMode.props.onChange({ target: { value: "mouse" } });
  await nextTick();
  assert.equal(preview().children[0].children[0].props.d, samplePath(30));
  inputMode.props.onChange({ target: { value: "pen" } });
  await togglePalette();

  send("down", 10, .5);
  send("move", 20, .5);
  send("up", 25, 0);
  ui.button("Ballpoint").props.onClick();
  byLabel("Pinned color 2, #2357b5").props.onClick();
  set(width(), 53);
  send("down", 30, .1);
  send("move", 80, .9);
  send("up", 90, 0);
  await togglePalette();
  assert.ok(byLabel("Recent color #2357b5"));
  assert.equal(ui.nodes().some(node => node.props.type === "color"), false);
  assert.equal(preview().children[1].text, "Ballpoint · #2357b5 · 5.3 px");
  assert.equal(preview().children[0].children[0].props.opacity, 1);
  const ballpointPath = preview().children[0].children[0].props.d;
  set(width(), 80);
  await nextTick();
  assert.equal(preview().children[1].text, "Ballpoint · #2357b5 · 8 px");
  assert.notEqual(preview().children[0].children[0].props.d, ballpointPath);
  set(width(), 53);
  await togglePalette();

  ui.button("Highlighter").props.onClick();
  send("down", 30, .1);
  send("move", 80, .9);
  send("move", -5, .9);
  send("move", 100, .5);
  send("up", 150, 0);
  send("down", 30, .7);
  send("up", 80, 0);
  await togglePalette();
  assert.deepEqual(paths().map(path => path.props.opacity), [.32, .32, 1, 1]);
  assert.equal(preview().children[1].text, "Highlighter · #f5c744 · 18 px");
  assert.equal(preview().children[0].children[0].props.opacity, .32);
  assert.equal(preview().children[0].children.find(node => node.props.class === "ink-sample-mark").props.stroke, INK_COLOR);
  assert.equal(ui.nodes().filter(node => node.props["aria-label"] === "Recent color #f5c744").length, 1);
  await togglePalette();
  ui.button("Undo stroke").props.onClick();
  await nextTick();
  assert.deepEqual(paths().map(path => path.props.opacity), [.32, 1, 1]);
  ui.button("Redo stroke").props.onClick();

  ui.button("Ballpoint").props.onClick();
  await nextTick();
  assert.equal(width().props.value, 53);
  assert.equal(byLabel("Pinned color 2, #2357b5").props["aria-pressed"], true);
  send("down", 110, .8);
  send("up", 130, 0);
  await togglePalette();
  set(hex(), "#a1");
  await nextTick();
  assert.equal(hex().props.value, "#a1");
  assert.equal(hex().props["aria-invalid"], true);
  assert.equal(preview().children[0].children[0].props.fill, "#2357b5");
  hex().props.onBlur();
  await nextTick();
  assert.equal(hex().props.value, "#2357b5");
  set(hex(), "A1B2C3");
  await nextTick();
  assert.equal(hex().props["aria-invalid"], false);
  assert.equal(preview().children[0].children[0].props.fill, "#a1b2c3");
  const red = ui.nodes().find(node => node.tag === "label" && node.props.class === "ink-color-channel");
  assert.equal(red.children[0].text.trim(), "Red");
  assert.equal(red.children[1].props.value, 161);
  set(red.children[1], "99");
  await nextTick();
  assert.equal(hex().props.value, "#63b2c3");
  byLabel("Recent color #2357b5").props.onClick();
  await nextTick();
  assert.equal(hex().props.value, "#2357b5");
  set(hex(), "#a1b2c3");
  await togglePalette();
  send("move", 20, .7);
  send("down", 20, .7);
  send("cancel", 20, .7);
  await togglePalette();
  assert.equal(byLabel("Recent color #a1b2c3"), undefined);
  assert.equal(byLabel("Pinned color 1, #182525").props["aria-pressed"], false);
  const pinEditor = ui.nodes().find(node => node.props.class === "ink-pin-editor");
  assert.equal(pinEditor.tag, "details");
  assert.equal(pinEditor.props.open, undefined);
  assert.equal(pinEditor.children[0].text, "Edit pins");
  assert.equal(ui.button("Replace with current").parent.parent, pinEditor);
  ui.button("Replace with current").props.onClick();
  await nextTick();
  assert.ok(byLabel("Pinned color 1, #a1b2c3"));
  byLabel("Move pin right").props.onClick();
  await nextTick();
  assert.ok(byLabel("Pinned color 2, #a1b2c3"));
  assert.ok(byLabel("Pinned color 1, #2357b5"));

  ui.button("Add to note").props.onClick();
  const publication = ui.calls.shift();
  assert.equal(publication.command, "publish_sketch");
  const [highlight, repeated, fallback, blue, recalled, canceled] = decode(publication.args.svg);
  assert.equal(pathOf(highlight), paths()[0].props.d);
  assert.equal(repeated[3].length, 1);
  assert.deepEqual(highlight[3].map(run => run.map(([x,, w]) => [x, w])),
    [[[300, 180], [800, 180]], [[1000, 180], [1500, 180]]]);
  assert.deepEqual(fallback[3][0].map(point => point[2]), [30, 30, 30]);
  assert.deepEqual(blue.slice(0, 3), ["#2357b5", 53, 100]);
  assert.deepEqual(blue[3][0].map(point => point[2]), [53, 53, 53]);
  assert.deepEqual(recalled.slice(0, 3), blue.slice(0, 3));
  assert.equal(canceled[0], "#a1b2c3");
  publication.resolve({ asset: "rkn-sketch-" + "b".repeat(32) + ".svg" });
  await new Promise(setImmediate);
});
