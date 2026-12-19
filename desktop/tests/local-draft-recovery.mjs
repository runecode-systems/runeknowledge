import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { mount, selection, editInput } from "./renderer-harness.mjs";

const original = "\uFEFFfirst\r\noriginal  ";
const source = "\uFEFFfirst\r\nrecovered 🧭  ";
const version = (revision, token, draft = null) => ({ status: "ready", revision, token, draft });
const offered = (matchesBase = true) => ({ original, source, matchesBase });
const turn = () => new Promise(setImmediate);
const field = ui => ui.nodes().find(node => node.tag === "textarea");

function command(ui, name) {
  const call = ui.calls.shift();
  assert.equal(call?.command, name);
  return call;
}

async function reopen(ui, recovery, content = original, revision = "fresh") {
  const picking = ui.button("Open Notebook").props.onClick();
  command(ui, "choose_notebook").resolve(selection("2", ["A.md"]));
  await picking;
  const reading = ui.button("A.md").props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision, content, recovery });
  await reading;
  await nextTick();
}

async function recover(ui, recovery, content = original, revision = "verified") {
  const opening = ui.button("Recover draft").props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision, content, recovery });
  await opening;
  await turn();
}

test("restart offers explicit recovery and guarded Save clears only after exact reread", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()));
  assert.equal(field(ui), undefined);
  assert.equal(ui.calls.length, 0);
  await recover(ui, version("verified", "d4", offered()));
  assert.equal(field(ui).value, "first\nrecovered 🧭  ");
  assert.equal(ui.protectClose(), false);
  assert.equal(ui.calls.length, 0);

  const saving = ui.button("Save").props.onClick();
  const save = command(ui, "save_note");
  assert.deepEqual(save.args, { session: "2", path: "A.md", revision: "verified", source });
  save.resolve({ ...save.args, outcome: "committed" });
  await turn();
  const read = command(ui, "read_note");
  assert.equal(ui.calls.length, 0);
  read.resolve({ session: "2", path: "A.md", revision: "after", content: source,
    recovery: version("after", "d4", offered(false)) });
  await turn();
  const cleanup = command(ui, "update_draft");
  assert.deepEqual(cleanup.args, { session: "2", path: "A.md", revision: "after", token: "d4", source: null });
  cleanup.resolve("a5");
  await saving;
  assert.equal(field(ui), undefined);
  assert.ok(ui.button("Edit Source"));
});

test("changed original opens a copyable comparison and discard waits for acknowledgement", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("comparison", "d4", offered(false)), "External\r\nchange\n", null);
  assert.equal(field(ui), undefined);
  await recover(ui, version("verified", "d4", offered(false)), "External\r\nchange\n", null);
  assert.equal(field(ui).value, "first\nrecovered 🧭  ");
  assert.equal(field(ui).props.readonly, true);
  assert.equal(ui.button("Save").props.disabled, true);
  assert.ok(ui.nodes().some(node => node.text === "Current on-disk source"));
  ui.button("Discard changes").props.onClick();
  await turn();
  const lost = command(ui, "update_draft");
  lost.reject("draft_conflict");
  await turn();
  assert.equal(field(ui).value, "first\nrecovered 🧭  ");
  assert.ok(ui.nodes().some(node => node.text.includes("Could not confirm discard")));
  ui.button("Discard changes").props.onClick();
  await turn();
  const discard = command(ui, "update_draft");
  assert.equal(discard.args.token, "d4");
  assert.equal(discard.args.source, null);
  discard.resolve("a5");
  await turn();
  assert.equal(field(ui), undefined);
});

test("IME, undo and redo coalesce behind a checkpoint and Save fences the latest edit", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), "base");
  await ui.button("Edit Source").props.onClick();
  const editor = field(ui);
  editor.setSelectionRange(4, 4, "none");
  editor.props.onCompositionstart();
  editInput(editor, "insertCompositionText", "baseと", 5, { isComposing: true });
  await turn();
  assert.equal(ui.calls.length, 0);
  editor.props.onCompositionend({ target: editor, data: "東京" });
  await turn();
  const first = command(ui, "update_draft");
  assert.equal(first.args.source, "base東京");
  editInput(editor, "insertFromComposition", "base東京", 6, { data: "東京" });
  assert.equal(ui.protectClose(), true);
  await nextTick();
  ui.button("Undo").props.onClick();
  await nextTick();
  ui.button("Redo").props.onClick();
  editInput(editor, "insertText", "base東京!", 7);
  await turn();
  assert.equal(ui.calls.length, 0);
  const saving = ui.button("Save").props.onClick();
  assert.equal(ui.calls.length, 0);
  first.resolve("d1");
  await turn();
  const second = command(ui, "update_draft");
  assert.equal(second.args.token, "d1");
  assert.equal(second.args.source, "base東京!");
  assert.ok(ui.nodes().some(node => node.text.includes("Keeping a local recovery copy")));
  second.resolve("d2");
  await turn();
  const save = command(ui, "save_note");
  save.resolve({ ...save.args, outcome: "precommit_failure" });
  await saving;
  assert.equal(ui.protectClose(), false);
  assert.ok(ui.nodes().some(node => node.text === "Local recovery copy is up to date."));
});

test("an unacknowledged checkpoint does not block Save and stale cleanup leaves the newer draft", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), "base");
  await ui.button("Edit Source").props.onClick();
  editInput(field(ui), "insertText", "final", 5);
  await turn();
  const delayed = command(ui, "update_draft");
  const saving = ui.button("Save").props.onClick();
  t.mock.timers.tick(2_000);
  await turn();
  const save = command(ui, "save_note");
  save.resolve({ ...save.args, outcome: "committed" });
  await turn();
  const newer = { original: "base", source: "a newer draft", matchesBase: false };
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision: "after", content: "final",
    recovery: version("after", "d9", newer) });
  await turn();
  const cleanup = command(ui, "update_draft");
  assert.equal(cleanup.args.token, "a0");
  delayed.resolve("d1");
  cleanup.reject("draft_conflict");
  await saving;
  assert.ok(ui.nodes().some(node => node.text.includes("cleanup could not be confirmed")));
  await recover(ui, version("verified", "d9", newer), "final");
  assert.equal(field(ui).value, newer.source);
});

test("explicit discard on reopen never submits canonical Markdown", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()));
  ui.button("Discard saved draft").props.onClick();
  const discard = command(ui, "update_draft");
  assert.equal(discard.args.source, null);
  assert.equal(field(ui), undefined);
  discard.resolve("a5");
  await turn();
  assert.ok(ui.button("Edit Source"));
  assert.equal(ui.calls.length, 0);
});

test("recovery revalidates a cached offer before exposing it", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()));
  const opening = ui.button("Recover draft").props.onClick();
  command(ui, "read_note").reject("notebook_changed");
  await opening;
  await turn();
  assert.equal(field(ui), undefined);
  assert.ok(!ui.nodes().some(node => node.text.includes("recovered 🧭")));
  assert.equal(ui.calls.length, 0);
});

test("Discard waits for an in-flight checkpoint and uses its acknowledged token", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), "base");
  await ui.button("Edit Source").props.onClick();
  editInput(field(ui), "insertText", "draft", 5);
  await turn();
  const checkpoint = command(ui, "update_draft");
  ui.button("Discard changes").props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.equal(field(ui).value, "draft");
  checkpoint.resolve("d1");
  await turn();
  const discard = command(ui, "update_draft");
  assert.equal(discard.args.token, "d1");
  assert.equal(discard.args.source, null);
  discard.resolve("a2");
  await turn();
  assert.equal(field(ui), undefined);
  assert.equal(ui.calls.length, 0);
});
