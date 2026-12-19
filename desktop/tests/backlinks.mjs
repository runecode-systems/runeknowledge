import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { renderedText, mount, selection, editableNote, splitChoice } from "./renderer-harness.mjs";

test("backlinks are scoped to a displayed note and stale replies cannot cross tabs", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "F/Target.md";
  const source = "Source.md";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [path, source]));
  await picking;

  async function open(label, target) {
    const opening = ui.button(label).props.onClick();
    const read = ui.calls.shift();
    assert.equal(read.args.path, target);
    read.resolve({ session: "1", path: target, revision: null, content: "read-only fixture" });
    await opening;
  }
  await open(path, path);
  assert.ok(ui.nodes().some(node => node.text.includes("safe editing snapshot is unavailable")));
  const pending = ui.button("Find backlinks").props.onClick();
  const lookup = ui.calls.shift();
  assert.deepEqual(lookup.args, { session: "1", path });
  await open(source, source);
  lookup.resolve({ session: "1", path, hits: [{ path: source, line: 3 }], truncated: false });
  await pending;
  assert.ok(!ui.nodes().some(node => renderedText(node) === "Source.md · line 3"));
  const tab = ui.button("Switch to " + path);
  tab.focus();
  await open("Switch to " + path, path);
  assert.ok(ui.focused === tab, "selecting a reading tab keeps focus on the tab");
  const repeat = ui.button("Find backlinks").props.onClick();
  ui.calls.shift().resolve({ session: "1", path, hits: [{ path: source, line: 3 }], truncated: false });
  await repeat;
  await open("Open backlink source Source.md, line 3", source);
  assert.equal(ui.button("Switch to " + source).props["aria-current"], "true");
});

test("opening a backlink to the beside pane focuses its draft without rereading", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const target = "Target.md";
  const source = "Source.md";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [target, source]));
  await picking;

  async function open(button, path) {
    const opening = button.props.onClick();
    const read = ui.calls.shift();
    assert.equal(read.args.path, path);
    read.resolve({ session: "1", path, revision: path === source ? "source-rev" : null, content: "# Original" });
    await opening;
  }
  await open(ui.button(source), source);
  await open(ui.button(target), target);
  await open(await splitChoice(ui, target, source), source);
  const lookup = ui.button("Find backlinks").props.onClick();
  ui.calls.shift().resolve({ session: "1", path: target, hits: [{ path: source, line: 3 }], truncated: false });
  await lookup;
  await ui.button("Edit Source").props.onClick();
  const field = ui.nodes().find(node => node.props.id === "beside-source-draft");
  const draft = "# Unsaved source";
  field.props.onInput({ target: { value: draft } });
  field.setSelectionRange(2, 5, "backward");
  field.scrollTop = 18;
  await nextTick();

  const row = ui.button("Open backlink source Source.md, line 3");
  row.focus();
  await row.props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.ok(ui.focused === field);
  assert.equal(field.props.value, draft);
  assert.deepEqual([field.selectionStart, field.selectionEnd, field.selectionDirection, field.scrollTop],
    [2, 5, "backward", 18]);
  assert.equal(ui.button("Close tab " + source).props.disabled, true);
});

test("a backlink response from before editing cannot replace a later lookup on the same note", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "original");
  await ui.button("Cancel").props.onClick();
  const old = ui.button("Find backlinks").props.onClick();
  const oldLookup = ui.calls.shift();
  await ui.button("Edit Source").props.onClick();
  await ui.button("Cancel").props.onClick();
  const fresh = ui.button("Find backlinks").props.onClick();
  const freshLookup = ui.calls.shift();
  oldLookup.resolve({ session: "1", path: "A.md", hits: [], truncated: false });
  await old;
  assert.equal(ui.button("Find backlinks").props.disabled, true);
  assert.ok(ui.nodes().some(node => node.text === "Finding backlinks…"));
  freshLookup.resolve({ session: "1", path: "A.md", hits: [{ path: "B.md", line: 1 }], truncated: false });
  await fresh;
  assert.ok(ui.button("Open backlink source B.md, line 1"));
});
