import assert from "node:assert/strict";
import test from "node:test";
import {
  Sketch, encode, decode, sample, strokePath, toolFor,
  MAX_BYTES, MAX_STROKES, MAX_POINTS, MAX_TOTAL_POINTS,
} from "./ink.mjs";

const bytes = source => new TextEncoder().encode(source);

test("pen-only policy, explicit mouse, and standard pen eraser signals", () => {
  const press = (pointerType, button = 0, buttons = 1) => ({ pointerType, button, buttons });
  assert.equal(toolFor(press("touch"), "pen", "draw"), null);
  assert.equal(toolFor(press("touch"), "mouse", "erase"), null);
  assert.equal(toolFor(press("mouse"), "pen", "draw"), null);
  assert.equal(toolFor(press("mouse"), "mouse", "draw"), "draw");
  assert.equal(toolFor(press("mouse", 2), "mouse", "draw"), null);
  assert.equal(toolFor(press("pen", 5, 32), "pen", "draw"), "erase");
  assert.equal(toolFor(press("pen", 0, 32), "pen", "draw"), "erase");
  assert.equal(toolFor(press("pen"), "pen", "erase"), "erase");
});

test("pressure maps to bounded editable widths and produces round dots", () => {
  const light = sample(20, 20, 0.1);
  const heavy = sample(25, 20, 0.9);
  assert.ok(light[2] < heavy[2]);
  assert.deepEqual(sample(-1, 900, 0), [0, 6000, 30]);
  assert.equal(sample(25, 20, 0, heavy[2])[2], heavy[2]);
  assert.equal(sample(25, 20, 2)[2], 74);
  assert.match(strokePath([light]), /^M.*A.*A.*Z$/);
  assert.match(strokePath([light, heavy]), /L.*L.*L.*Z$/);
});

test("interruption keeps only the owner’s samples and requires a new contact", () => {
  const sketch = new Sketch();
  const start = sample(20, 20, 0.1);
  const last = sample(21, 21, 0.2);
  const later = sample(50, 50, 0.3);
  assert.ok(sketch.begin(1, "draw", start));
  assert.ok(!sketch.begin(2, "draw", later));
  sketch.move(2, later);
  assert.ok(!sketch.finish(2));
  sketch.move(1, last);
  assert.ok(sketch.finish(1));
  sketch.move(1, later);
  assert.ok(!sketch.finish(1));
  assert.ok(sketch.begin(1, "draw", later));
  sketch.finish(1);
  assert.deepEqual(sketch.strokes, [[start, last], [later]]);
});

test("a swept eraser removes whole groups and undo and redo restore the gesture", () => {
  const sketch = new Sketch();
  const retained = [sample(200, 200, 0)];
  const erased = [sample(20, 50, 0.1), sample(80, 50, 0.8)];
  sketch.reopen([erased, retained]);
  sketch.begin(1, "erase", sample(50, 20, 0));
  sketch.move(1, sample(50, 80, 0));
  sketch.finish(1);
  assert.deepEqual(sketch.strokes, [retained]);
  sketch.undo();
  assert.deepEqual(sketch.strokes, [erased, retained]);
  sketch.redo();
  assert.deepEqual(sketch.strokes, [retained]);
  sketch.undo();
  sketch.begin(1, "draw", sample(300, 300, 0));
  sketch.finish(1);
  assert.equal(sketch.future.length, 0);
});

test("round trip preserves editable groups and widths at capacity", () => {
  const strokes = Array.from({ length: MAX_TOTAL_POINTS / MAX_POINTS }, (_, row) =>
    Array.from({ length: MAX_POINTS }, (_, column) => sample(column % 2 ? 960 : 0, row, column % 2 ? 1 : 0.1)));
  const svg = encode(strokes);
  const file = bytes(svg);
  assert.ok(file.length <= MAX_BYTES);
  const opened = decode(file);
  assert.deepEqual(opened, strokes);
  assert.equal(encode(opened), svg);

  const sketch = new Sketch();
  sketch.reopen(opened);
  assert.ok(!sketch.begin(1, "draw", sample(20, 20, 0)));
  sketch.begin(1, "erase", sample(20, 3, 0));
  sketch.finish(1);
  assert.equal(sketch.strokes.length, 0);
  sketch.undo();
  assert.deepEqual(sketch.strokes, strokes);
});

test("reopen refuses changes, active markup, resource URLs, and foreign SVG", () => {
  const svg = encode([[sample(30, 30, 0)]]);
  for (const modified of [
    '<svg xmlns="http://www.w3.org/2000/svg"/>',
    "\uFEFF" + svg,
    svg.trimEnd(),
    svg.replace("<path", '<path onclick="alert(1)"'),
    svg.replace("<path", "<script>alert(1)</script><path"),
    svg.replace("<path", '<image href="https://example.invalid/image"/><path'),
    svg.replace('fill="#182525"', 'fill="url(https://example.invalid/style.svg#ink)"'),
    svg.replace("<path", '<foreignObject width="10" height="10"/><path'),
    svg.replace('d="M', 'd="M9'),
    svg.replace("300,300,30", "301,300,30"),
  ]) assert.throws(() => decode(bytes(modified)));
  assert.throws(() => decode(new Uint8Array([0xff])));
});

test("reopen refuses oversized files, invalid numeric arrays, and excessive geometry", () => {
  const point = [0, 0, 30];
  const svg = encode([]);
  const metadata = value => bytes(svg.replace("[]", value));
  assert.throws(() => decode(new Uint8Array(MAX_BYTES + 1)), /size limit/);
  for (const invalid of [
    "[[[[0]]]]", "[[{\"x\":0}]]", "[[[0,0,null]]]", "[[[1e999,0,30]]]",
    "[[[-1,0,30]]]", "[[[9601,0,30]]]", "[[[0,6001,30]]]", "[[[0,0,75]]]",
    "[[[]]]", "[[]]", JSON.stringify(Array(MAX_STROKES + 1).fill([point])),
    JSON.stringify([Array(MAX_POINTS + 1).fill(point)]),
    JSON.stringify([...Array(MAX_TOTAL_POINTS / MAX_POINTS).fill(Array(MAX_POINTS).fill(point)), [point]]),
  ]) assert.throws(() => decode(metadata(invalid)));
});
