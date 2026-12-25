import assert from "node:assert/strict";
import test from "node:test";
import { editableNote, editInput, mount, selection, splitChoice } from "./renderer-harness.mjs";

const turn = () => new Promise(setImmediate);
function command(ui, name) {
  const call = ui.calls.shift();
  assert.equal(call?.command, name);
  return call;
}

test("returning to an edited tab checks its pinned revision and ignores a retired reply", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "base");
  editInput(field, "insertFromPaste", "local draft", 11);
  editInput(field, "insertFromPaste", "second edit", 11);
  ui.button("Undo").props.onClick();
  await turn();
  assert.equal(ui.button("Undo").props.disabled, false);
  assert.equal(ui.button("Redo").props.disabled, false);
  ui.captureProbes();
  ui.dispatch("focus", {});
  const retired = command(ui, "probe_note");
  const opening = ui.button("B.md").props.onClick();
  command(ui, "read_note").resolve({ session: "1", path: "B.md", revision: "b", content: "healthy B" });
  await opening;
  retired.resolve({ ...retired.args, sameBase: false, get current() { assert.fail("retired bytes read"); } });
  await turn();
  assert.ok(ui.button("Edit Source"));
  assert.ok(!ui.nodes().some(node => node.text === "Saving paused"));

  await ui.button("Switch to A.md").props.onClick();
  const fresh = command(ui, "probe_note");
  assert.deepEqual(fresh.args, { session: "1", path: "A.md", revision: "first" });
  const outside = "\uFEFFoutside\r\nchanged\n";
  fresh.resolve({ ...fresh.args, sameBase: false, current: outside });
  await turn();
  assert.equal(ui.button("Save").props.disabled, true);
  assert.equal(ui.button("Undo").props.disabled, true);
  assert.equal(ui.button("Redo").props.disabled, true);
  assert.ok(ui.nodes().some(node => node.tag === "pre" && node.text === outside));
  assert.ok(ui.nodes().some(node => node.tag === "pre" && node.text === "local draft"));
  assert.equal(ui.calls.length, 0);
});

test("a late retained comparison cannot survive closing its split or reopening that path", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const left = "Field/Same.md";
  const right = "Field /Same.md";
  const picking = ui.button("Open Notebook").props.onClick();
  command(ui, "choose_notebook").resolve(selection("1", [left, right]));
  await picking;
  const opening = ui.button(left).props.onClick();
  command(ui, "read_note").resolve({ session: "1", path: left, revision: "left", content: "left" });
  await opening;
  const split = async revision => {
    const pending = (await splitChoice(ui, left, right)).props.onClick();
    const read = command(ui, "read_note");
    assert.equal(read.args.path, right);
    read.resolve({ session: "1", path: right, revision: null, content: "mixed\r\nright\n", recovery: {
      status: "paused", revision, operations: [{ id: 1, evidence: "ambiguous" }, { id: 2, evidence: "superseded" }],
    } });
    await pending;
  };
  await split("right-first");
  const comparison = ui.button("Review Earlier verified Markdown").props.onClick();
  const old = command(ui, "read_recovery_version");
  assert.deepEqual(old.args, { session: "1", path: right, revision: "right-first", operation: 2 });
  await ui.button("Close split").props.onClick();
  await split("right-fresh");
  old.resolve({ ...old.args, evidence: "superseded", current: "old current", retained: "retired retained" });
  await comparison;
  assert.ok(!ui.nodes().some(node => node.text === "retired retained"));

  const originals = Object.getOwnPropertyDescriptor(navigator, "clipboard");
  t.after(() => {
    if (originals) Object.defineProperty(navigator, "clipboard", originals);
    else delete navigator.clipboard;
  });
  let copied;
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: {
    async writeText(source) { copied = source; },
  } });
  const visible = ui.button("Review Earlier verified Markdown").props.onClick();
  const fresh = command(ui, "read_recovery_version");
  assert.equal(fresh.args.revision, "right-fresh");
  const retained = "\uFEFF  earlier 🧭\r\n\tline  ";
  fresh.resolve({ ...fresh.args, evidence: "superseded", current: "mixed\r\nright\n", retained });
  await visible;
  const copy = ui.button("Copy Earlier verified Markdown");
  await copy.props.onClick({ currentTarget: copy });
  assert.equal(copied, retained);
  navigator.clipboard.writeText = async () => { throw new Error("clipboard denied"); };
  copy.focus();
  await copy.props.onClick({ currentTarget: copy });
  assert.ok(ui.nodes().some(node => node.text.includes("Clipboard unavailable")));
  const source = ui.nodes().find(node => node.tag === "pre" && node.text === retained);
  assert.equal(source.props.tabindex, "0");
  assert.equal(ui.focused, source);
  assert.equal(ui.selectedNode, source);

  const staleCopy = copy.props.onClick;
  await ui.button("Close split").props.onClick();
  const staleWrites = [];
  navigator.clipboard.writeText = source => { staleWrites.push(source); };
  await staleCopy({ currentTarget: copy });
  // Even pairing an old handler with a connected control must not dispatch.
  await staleCopy({ currentTarget: ui.button("Edit Source") });
  assert.deepEqual(staleWrites, []);
});

for (const retire of ["switch", "replace", "invalidate", "current"]) {
  test(`retained comparison scopes Notebook identity failures to its live view (${retire})`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const pick = async (session, paths) => {
      const choosing = ui.button("Open Notebook").props.onClick();
      command(ui, "choose_notebook").resolve(selection(session, paths));
      await choosing;
    };
    const open = async (session, path, content, recovery) => {
      const opening = ui.button(path).props.onClick();
      command(ui, "read_note").resolve({ session, path, revision: "note", content, recovery });
      await opening;
    };
    const recovery = { status: "paused", revision: "scoped", operations: [{ id: 0, evidence: "prepared" }] };
    await pick("1", ["A.md", "B.md"]);
    await open("1", "A.md", "A", recovery);
    const reviewing = ui.button("Review Pending recovery copy").props.onClick();
    const comparison = command(ui, "read_recovery_version");
    assert.equal(comparison.args.path, "A.md");

    if (retire === "replace") {
      await pick("2", ["B.md"]);
      await open("2", "B.md", "healthy B");
    } else if (retire === "switch") {
      await open("1", "B.md", "healthy B");
    } else if (retire === "invalidate") {
      const opening = ui.button("B.md").props.onClick();
      command(ui, "read_note").reject("notebook_changed");
      await opening;
    }
    if (retire === "invalidate") {
      comparison.resolve({ ...comparison.args, evidence: "prepared",
        current: "late current A", retained: "late retained A" });
    } else {
      comparison.reject(retire === "current" ? "notebook_changed" : "inactive_session");
    }
    await reviewing;
    await turn();
    if (retire === "replace" || retire === "switch") {
      assert.ok(ui.button("Edit Source"));
      assert.ok(ui.nodes().some(node => node.text === "healthy B"));
    } else {
      assert.ok(ui.button("Open Notebook"));
      assert.ok(!ui.nodes().some(node => node.text === "A.md" || node.text === "B.md"));
      assert.ok(!ui.nodes().some(node => node.text === "late retained A"));
    }
    assert.equal(ui.calls.length, 0);
  });
}
