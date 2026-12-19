import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { mount, selection, editableNote } from "./renderer-harness.mjs";

test("unchanged save allows the next edit to save against the same revision", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const original = "\uFEFFfirst 🧭\r\n\tlast line  ";
  const modified = "\uFEFFfirst 🧭\r\n\tlast entry  ";
  await editableNote(ui, original);
  const untouched = ui.button("Save").props.onClick();
  const noop = ui.calls.shift();
  assert.equal(noop.command, "save_note");
  assert.deepEqual(noop.args, { session: "1", path: "A.md", revision: "first", source: original });
  noop.resolve({ ...noop.args, outcome: "unchanged" });
  await untouched;
  assert.ok(ui.nodes().some(node => node.text === "Unchanged."));
  assert.equal(ui.protectClose(), false);
  assert.equal(ui.calls.length, 0);

  await ui.button("Edit Source").props.onClick();
  const editing = ui.nodes().find(node => node.tag === "textarea");
  assert.equal(editing.props.value, "first 🧭\n\tlast line  ");
  editing.props.onInput({ target: { value: "first 🧭\n\tlast entry  " } });
  const pending = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  assert.equal(save.command, "save_note");
  assert.deepEqual(save.args, { session: "1", path: "A.md", revision: "first", source: modified });
  save.resolve({ ...save.args, outcome: "committed" });
  await new Promise(setImmediate);
  const refresh = ui.calls.shift();
  assert.equal(refresh.command, "read_note");
  assert.deepEqual(refresh.args, { session: "1", path: "A.md", order: 2, recover: "first" });
  refresh.resolve({ session: "1", path: "A.md", revision: "second", content: modified });
  await pending;
  assert.ok(ui.nodes().some(node => node.text === "Saved."));
  assert.equal(ui.protectClose(), false);
});

test("explicit save preserves CRLF, guards navigation, composition and double submission", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const editing = await editableNote(ui, "\uFEFFfirst\r\noriginal");
  assert.equal(editing.props.value, "first\noriginal");
  editing.props.onCompositionstart();
  editing.props.onInput({ target: { value: "first\n🧭  " } });
  await nextTick();
  assert.equal(ui.button("Save").props.disabled, true);
  await ui.button("Save").props.onClick();
  await ui.button("B.md").props.onClick();
  await ui.button("Open Notebook").props.onClick();
  for (const label of ["Browse folders", "Show containing folder"]) {
    const control = ui.button(label);
    assert.equal(control.props.disabled, true);
    await control.props.onClick();
  }
  assert.equal(ui.focused, editing);
  assert.equal(ui.button("Search").props.disabled, true);
  await ui.submitSearch("blocked during composition");
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.protectClose(), true);

  editing.props.onCompositionend({ target: { value: "first\n🧭  " } });
  const pending = ui.button("Save").props.onClick();
  await ui.button("Save").props.onClick();
  await ui.button("Discard changes").props.onClick();
  await ui.button("Show containing folder").props.onClick();
  await ui.submitSearch("blocked during Save");
  assert.equal(ui.calls.length, 1);
  const save = ui.calls.shift();
  assert.equal(save.command, "save_note");
  assert.deepEqual(save.args, { session: "1", path: "A.md", revision: "first", source: "\uFEFFfirst\r\n🧭  " });
  save.resolve({ ...save.args, outcome: "committed" });
  await new Promise(setImmediate);
  const refresh = ui.calls.shift();
  assert.deepEqual(refresh.args, { session: "1", path: "A.md", order: 2, recover: "first" });
  refresh.resolve({ session: "1", path: "A.md", revision: "second", content: save.args.source });
  await pending;
  assert.equal(ui.protectClose(), false);
  assert.ok(ui.button("Edit Source"));
  await ui.button("Show containing folder").props.onClick();
  assert.ok(ui.button("All notes"));
  assert.equal(ui.button("A.md").props["aria-current"], "true");
  assert.equal(ui.calls.length, 0);
});

test("a failed refresh after commit still guards close when the draft matches the old source", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const editing = await editableNote(ui, "original");
  editing.props.onInput({ target: { value: "committed edit" } });
  const pending = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  save.resolve({ ...save.args, outcome: "committed" });
  await new Promise(setImmediate);
  const refresh = ui.calls.shift();
  assert.equal(refresh.command, "read_note");
  assert.deepEqual(refresh.args, { session: "1", path: "A.md", order: 2, recover: "first" });
  refresh.reject("read_failed");
  await pending;
  assert.ok(ui.nodes().some(node => node.text === "Saved, but the note could not be refreshed."));

  editing.props.onInput({ target: { value: "original" } });
  await nextTick();
  assert.equal(ui.protectClose(), true);
  await nextTick();
  assert.ok(ui.nodes().some(node => node.text === "Reread the original note or discard your draft before closing."));
  assert.ok(ui.nodes().some(node => node.text === "Your draft stays open. Review the save status before retrying."));
  assert.equal(ui.button("Save").props.disabled, true);
  await ui.button("Discard changes").props.onClick();
  await nextTick();
  assert.equal(ui.protectClose(), false);
  assert.equal(ui.nodes().some(node => node.tag === "textarea"), false);
  assert.equal(ui.calls.length, 0);
});

test("missing acknowledgement times out and ignores a late reply during recovery", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const ui = mount();
  t.after(() => ui.unmount());
  const editing = await editableNote(ui, "original");
  editing.props.onInput({ target: { value: "draft" } });
  const pending = ui.button("Save").props.onClick();
  const lost = ui.calls.shift();
  t.mock.timers.tick(10_000);
  await pending;
  assert.equal(editing.props.value, "draft");
  assert.equal(ui.protectClose(), true);
  assert.equal(ui.button("Discard changes").props.disabled, false);
  assert.ok(ui.nodes().some(node => node.text.includes("save outcome is unknown")));
  assert.equal(ui.button("Save").props.disabled, true);
  await ui.button("Save").props.onClick();
  assert.equal(ui.calls.length, 0);

  await ui.submitSearch("blocked during uncertain save");
  assert.equal(ui.calls.length, 0);
  const busyRead = ui.button("Reread original note").props.onClick();
  ui.calls.shift().reject("picker_busy");
  await busyRead;
  assert.equal(ui.button("Save").props.disabled, true);

  const reread = ui.button("Reread original note").props.onClick();
  const recovery = ui.calls.shift();
  await ui.submitSearch("blocked during recovery");
  lost.resolve({ ...lost.args, outcome: "committed" });
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.equal(editing.props.value, "draft");
  recovery.resolve({ session: "1", path: "A.md", content: "original", sameBase: true, revision: "fresh" });
  await reread;
  ui.button("Undo").props.onClick();
  await nextTick();
  assert.equal(editing.value, "original");
  ui.button("Redo").props.onClick();
  await nextTick();
  assert.equal(editing.value, "draft");
  const retry = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  assert.deepEqual(save.args, { session: "1", path: "A.md", source: "draft", revision: "fresh" });
  save.resolve({ ...save.args, outcome: "busy" });
  await retry;
  assert.equal(editing.props.value, "draft");
  assert.equal(ui.button("Save").props.disabled, false);
});

test("stale saves retain the draft and block overwrite after rereading", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const otherPath = "Nested/Child.md";
  const editing = await editableNote(ui, "original", otherPath);
  const nav = ui.nodes().find(node => node.tag === "nav");
  const hint = nav.querySelector("p");
  const child = ui.button(otherPath);
  const saveButton = ui.button("Save");
  assert.ok(ui.focused === editing, "editing focuses the draft");
  assert.equal(nav.props["aria-describedby"], hint.props.id);
  assert.equal(hint.text, "You can switch notes and return to this draft.");
  editing.props.onInput({ target: { value: "draft" } });
  await nextTick();
  assert.equal(hint.text, "Your draft stays open when you switch notes.");
  const pending = saveButton.props.onClick();
  await nextTick();
  assert.match(saveButton.props.class, /\bis-pending\b/);
  const save = ui.calls.shift();
  save.resolve({ ...save.args, outcome: "stale" });
  await pending;
  assert.doesNotMatch(saveButton.props.class, /\bis-pending\b/);
  assert.equal(hint.text, "Your draft stays open. Review the save status before retrying.");
  const rereadButton = ui.button("Reread original note");
  const reread = rereadButton.props.onClick();
  await nextTick();
  assert.match(rereadButton.props.class, /\bis-pending\b/);
  ui.calls.shift().resolve({ session: "1", path: "A.md", content: "external", revision: "new" });
  await reread;
  assert.doesNotMatch(rereadButton.props.class, /\bis-pending\b/);
  assert.doesNotMatch(child.props.class ?? "", /\bis-pending\b/);
  assert.equal(child.props.disabled, false);
  assert.equal(child.props["aria-disabled"], false);
  await ui.button("Show containing folder").props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.button("A.md").props["aria-current"], "true");
  assert.ok(ui.focused === editing, "blocked navigation leaves focus on the draft");
  assert.equal(ui.button("Save").props.disabled, true);
  assert.equal(editing.props.value, "draft");
  assert.ok(ui.nodes().some(node => node.tag === "pre" && node.text === "external"));

  ui.button("Undo").props.onClick();
  await nextTick();
  assert.equal(editing.value, "original");
  assert.equal(saveButton.props.disabled, true);
  assert.ok(ui.nodes().some(node => node.tag === "pre" && node.text === "external"));
  ui.button("Redo").props.onClick();
  await nextTick();
  assert.equal(editing.value, "draft");

  assert.equal(ui.protectClose(), true);
  await ui.button("Discard changes").props.onClick();
  await nextTick();
  assert.equal(nav.props["aria-describedby"], undefined);
  assert.ok(!ui.nodes().includes(hint));
  assert.equal(child.props.disabled, false);
  assert.equal(child.props["aria-disabled"], false);
  assert.equal(ui.focused, ui.button("Edit Source"));
  assert.ok(ui.nodes().some(node => node.text === "external"));
});

for (const invalidation of ["invalidated", "inactive_session", "notebook_changed"]) {
  test(`discard after ${invalidation} removes the Notebook and focuses Open Notebook`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const edit = await editableNote(ui, "original", "Nested/Child/Note.md", "Nested");
    const click = label => ui.button(label).props.onClick();
    const pane = ui.nodes().find(n => n.tag === "section");
    const folderControls = ["Up to parent folder", "All notes", "Open folder Nested/Child/", "Show containing folder"];
    async function assertFolderBlocked() {
      for (const label of folderControls) {
        assert.equal(ui.button(label).props.disabled, true);
        await click(label);
      }
      assert.ok(ui.nodes().some(n => n.text === "Nested/"));
      assert.equal(ui.focused, edit);
    }

    edit.props.onCompositionstart();
    edit.props.onInput({ target: { value: "draft" } });
    await nextTick();
    await assertFolderBlocked();
    assert.equal(ui.calls.length, 0);
    edit.props.onCompositionend({ target: { value: "draft" } });

    const pending = click("Save");
    const save = ui.calls.shift();
    assert.equal(save.command, "save_note");
    assert.deepEqual(save.args, { session: "1", path: "A.md", revision: "first", source: "draft" });
    await assertFolderBlocked();
    await click("Discard changes");
    assert.equal(ui.calls.length, 0);
    save.resolve({ ...save.args, outcome: invalidation === "invalidated" ? "invalidated" : "stale" });
    await pending;
    if (invalidation !== "invalidated") {
      const pendingRead = click("Reread original note");
      const reread = ui.calls.shift();
      assert.equal(reread.command, "read_note");
      assert.deepEqual(reread.args, { session: "1", path: "A.md", order: 2, recover: "first" });
      await assertFolderBlocked();
      await click("Discard changes");
      assert.equal(ui.calls.length, 0);
      reread.reject(invalidation);
      await pendingRead;
    }
    assert.equal(edit.props.value, "draft");
    assert.equal(ui.button("Save").props.disabled, true);
    assert.ok(!ui.nodes().some(n => n.text === "Reread original note"));
    assert.equal(ui.protectClose(), true);
    await click("Discard changes");
    await nextTick();
    assert.ok(!ui.nodes().some(n => n.tag === "nav" || n.tag === "textarea" || n === pane));
    assert.ok(ui.nodes().some(n => n.text === "Notebook unavailable"));
    assert.equal(ui.focused, ui.button("Open Notebook"));
    assert.equal(ui.protectClose(), false);
    assert.equal(ui.calls.length, 0);
  });
}

test("discarding a stale draft without rereading clears selection and keeps the current folder", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const edit = await editableNote(ui, "original", "Nested/Child.md", "Nested");
  edit.props.onInput({ target: { value: "draft" } });
  const pending = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  save.resolve({ ...save.args, outcome: "stale" });
  await pending;
  await ui.button("Discard changes").props.onClick();
  await nextTick();
  assert.ok(!ui.nodes().some(n => n.text === "Show containing folder" || n.props["aria-label"] === "Containing folders"));
  assert.ok(ui.nodes().some(n => n.text === "Select a note to read it."));
  assert.ok(ui.nodes().some(n => n.text === "Nested/"));
  assert.equal(ui.focused, ui.nodes().find(n => n.tag === "section"));
  await ui.button("All notes").props.onClick();
  assert.equal(ui.button("A.md").props["aria-current"], undefined);
  assert.equal(ui.calls.length, 0);
});

test("durability warning survives a canonical reread of the submitted bytes", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const editing = await editableNote(ui, "original");
  editing.props.onInput({ target: { value: "draft" } });
  const pending = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  save.resolve({ ...save.args, outcome: "committed_durability_unconfirmed" });
  await pending;
  assert.equal(ui.button("Save").props.disabled, true);

  const reread = ui.button("Reread original note").props.onClick();
  ui.calls.shift().resolve({ session: "1", path: "A.md", content: "draft", revision: "fresh" });
  await reread;
  assert.ok(ui.nodes().some(node => node.props.role === "status"
    && node.text.includes("Durability is unconfirmed") && node.text.includes("present on disk")));
  assert.equal(ui.nodes().some(node => node.tag === "textarea"), false);
});

test("discard after recovery retains the refreshed canonical revision", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const editing = await editableNote(ui, "original");
  editing.props.onInput({ target: { value: "first draft" } });
  const saving = ui.button("Save").props.onClick();
  ui.calls.shift().reject("lost acknowledgement");
  await saving;
  const recovery = ui.button("Reread original note").props.onClick();
  ui.calls.shift().resolve({
    session: "1", path: "A.md", content: "original", sameBase: true, revision: "fresh",
  });
  await recovery;
  await ui.button("Discard changes").props.onClick();
  await ui.button("Edit Source").props.onClick();
  const freshEditor = ui.nodes().find(node => node.tag === "textarea");
  freshEditor.props.onInput({ target: { value: "second draft" } });
  const savingAgain = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  assert.equal(save.args.revision, "fresh");
  assert.equal(save.args.source, "second draft");
  save.resolve({ ...save.args, outcome: "busy" });
  await savingAgain;
});
