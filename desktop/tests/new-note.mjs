import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { mount, selection, editableNote, editInput, splitChoice, renderedText } from "./renderer-harness.mjs";

const settle = () => new Promise(setImmediate);

function take(ui, command) {
  const call = ui.calls.shift();
  assert.equal(call?.command, command);
  return call;
}

async function prepare(ui, folder, destination) {
  const trigger = ui.button("New Note");
  trigger.props.onClick({ ctrlKey: true });
  trigger.props.onClick({ ctrlKey: true });
  await nextTick();
  const request = take(ui, "prepare_new_note");
  assert.deepEqual(request.args, { session: "1", folder });
  assert.equal(ui.calls.length, 0);
  request.resolve({ token: "7", destination });
  await settle();
  const dialog = ui.nodes().find(node => node.tag === "dialog");
  assert.equal(dialog.open, true);
  assert.equal(dialog.props["aria-labelledby"], "new-note-title");
  assert.ok(renderedText(dialog).includes(destination));
  assert.equal(ui.focused.props.id, "new-note-name");
  assert.equal(ui.calls.length, 0, "opening the form does not create a file");
  return dialog;
}

function submit(ui, name) {
  const field = ui.nodes().find(node => node.props.id === "new-note-name");
  field.props.onInput({ target: { value: name } });
  field.parent.props.onSubmit({ preventDefault() {} });
}

test("empty Notebook supports cancel, duplicate submission guard, editor entry and fresh search", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const pick = ui.button("Open Notebook").props.onClick();
  take(ui, "choose_notebook").resolve(selection("1"));
  await pick;
  const dialog = await prepare(ui, "", "/Fictional Notebook");
  const cancelling = dialog.props.onCancel({ preventDefault() {} });
  const cancel = take(ui, "cancel_new_note");
  assert.deepEqual(cancel.args, { session: "1", token: "7" });
  cancel.resolve();
  await cancelling;
  await settle();
  assert.ok(ui.focused === ui.button("New Note"));

  await prepare(ui, "", "/Fictional Notebook");
  submit(ui, "Field notes");
  submit(ui, "Field notes");
  const create = take(ui, "create_new_note");
  assert.deepEqual(create.args, { session: "1", token: "7", name: "Field notes", order: 1 });
  assert.equal(ui.calls.length, 0);
  create.resolve({ session: "1", path: "Field notes.md", content: "", revision: "fresh",
    paths: ["Field notes.md"] });
  await settle();
  assert.equal(ui.button("Field notes.md").props["aria-current"], "true");
  assert.equal(ui.focused.tag, "textarea");
  assert.equal(ui.focused.props.value, "");
  assert.equal(ui.calls.length, 0);
  await ui.button("Cancel").props.onClick();
  const searching = ui.submitSearch("Field");
  const search = take(ui, "search_notebook");
  assert.equal(search.args.session, "1");
  search.resolve({ session: "1", generation: search.args.order, hits: [
    { path: "Field notes.md", kind: "filename" },
  ], incomplete: false, truncated: false });
  await searching;
  assert.ok(ui.nodes().some(node => node.text.includes("Field notes.md")));
});

test("nested creation preserves a split and a primary draft through a failed submit", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const old = await editableNote(ui, "original", "Field/B.md", "Field");
  old.props.onInput({ target: { value: "keep this draft" } });
  await nextTick();
  const saveSelection = [2, 5, "forward"];
  old.setSelectionRange(...saveSelection);
  const split = await splitChoice(ui, "A.md", "Field/B.md");
  const opening = split.props.onClick();
  take(ui, "read_note").resolve({ session: "1", path: "Field/B.md", content: "beside", revision: "beside" });
  await opening;
  await prepare(ui, "Field", "/Fictional Notebook/Field");
  await ui.dispatch("keydown", { key: "s", metaKey: true });
  assert.equal(ui.calls.length, 0);
  submit(ui, "../bad");
  take(ui, "create_new_note").reject("invalid_name");
  await settle();
  assert.equal(ui.focused.props.id, "new-note-name");
  assert.ok(ui.nodes().some(node => node.props.role === "alert" && node.text.includes("reserved")));
  submit(ui, "New");
  take(ui, "create_new_note").resolve({ session: "1", path: "Field/New.md", content: "", revision: "new",
    recovery: { status: "ready", revision: "new", token: "a0", draft: null },
    paths: ["A.md", "Field/B.md", "Field/New.md"] });
  await settle();
  assert.equal(ui.focused.tag, "textarea");
  assert.ok(ui.button("Close split"));
  assert.equal(ui.button("Field/New.md").props["aria-current"], "true");
  editInput(ui.focused, "insertText", "new field notes", 15);
  await settle();
  const checkpoint = take(ui, "update_draft");
  assert.deepEqual(checkpoint.args, {
    session: "1", path: "Field/New.md", revision: "new", token: "a0", source: "new field notes",
  });
  checkpoint.resolve("d1");
  await settle();
  assert.ok(ui.nodes().some(node => node.text === "Local recovery copy is up to date."));
  await ui.button("Switch to A.md").props.onClick();
  const restored = ui.nodes().find(node => node.props.id === "source-draft");
  assert.equal(restored.props.value, "keep this draft");
  assert.deepEqual([restored.selectionStart, restored.selectionEnd, restored.selectionDirection], saveSelection);
  assert.equal(ui.calls.length, 0);
});

test("uncertain publication keeps the listing untouched and blocks repeat submit", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const pick = ui.button("Open Notebook").props.onClick();
  take(ui, "choose_notebook").resolve(selection("1"));
  await pick;
  const dialog = await prepare(ui, "", "/Fictional Notebook");
  submit(ui, "New");
  take(ui, "create_new_note").reject("creation_uncertain");
  await settle();
  take(ui, "cancel_new_note").resolve();
  assert.match(renderedText(dialog), /Creation could not be confirmed/);
  submit(ui, "New");
  assert.equal(ui.calls.length, 0);
  await ui.button("Cancel").props.onClick();
  await settle();
  assert.equal(ui.button("New Note").props.disabled, true);
  assert.ok(ui.focused === ui.button("Open Notebook"));
  assert.equal(ui.nodes().some(node => node.tag === "textarea"), false);
});

for (const stage of ["prepare", "create"]) {
  for (const timeout of [false, true]) {
    test(`${stage} can be dismissed ${timeout ? "after" : "before"} acknowledgement timeout`, async t => {
      t.mock.timers.enable({ apis: ["setTimeout"] });
      const ui = mount();
      t.after(() => ui.unmount());
      const pick = ui.button("Open Notebook").props.onClick();
      take(ui, "choose_notebook").resolve(selection("1"));
      await pick;
      let pending;
      if (stage === "prepare") {
        ui.button("New Note").props.onClick();
        await nextTick();
        pending = take(ui, "prepare_new_note");
      } else {
        await prepare(ui, "", "/Fictional Notebook");
        submit(ui, "Late");
        pending = take(ui, "create_new_note");
      }
      if (timeout) {
        t.mock.timers.tick(10_000);
        await settle();
        const alert = ui.nodes().find(node => node.props.role === "alert");
        assert.match(alert.text, /could not (be confirmed|confirm the destination)/i);
        submit(ui, "Late");
      }
      ui.button("Cancel").props.onClick();
      await nextTick();
      assert.equal(ui.nodes().some(node => node.tag === "dialog"), false);
      if (stage === "prepare") {
        pending.resolve({ token: "7", destination: "/Fictional Notebook" });
      } else {
        pending.resolve({ session: "1", path: "Late.md", content: "", revision: "late", paths: ["Late.md"] });
      }
      await settle();
      assert.deepEqual(take(ui, "cancel_new_note").args, { session: "1", token: "7" });
      assert.equal(ui.calls.length, 0);
      assert.equal(ui.button("New Note").props.disabled, stage === "create");
      assert.equal(ui.nodes().some(node => node.tag === "textarea"), false);
      assert.ok(!ui.nodes().some(node => node.tag === "button" && node.text === "Late.md"));
    });
  }
}
