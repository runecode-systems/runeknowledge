import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { mount, selection, editableNote, macKeys, linuxKeys, editorKey, historyInput, editInput } from "./renderer-harness.mjs";

test("platform shortcuts respect the native modifier and handled events", async () => {
  for (const [platform, expected, rejected, label] of [
    ["MacIntel", macKeys, linuxKeys, "Meta"],
    ["Linux x86_64", linuxKeys, macKeys, "Control"],
  ]) {
    const ui = mount(platform);
    try {
      const field = await editableNote(ui, "text");
      field.setSelectionRange(0, 4, "forward");
      for (const key of ["b", "k", "z"]) {
        assert.equal(editorKey(field, key, "Key" + key.toUpperCase(), rejected), false);
      }
      assert.equal(editorKey(field, "b", "KeyB", { ...expected, defaultPrevented: true }), false);
      assert.equal(field.value, "text");
      assert.equal(ui.button("Undo").props["aria-keyshortcuts"], label + "+Z");
      assert.equal(ui.button("Save").props["aria-keyshortcuts"], label + "+S");
      assert.equal(editorKey(field, "b", "KeyB", expected), true);
      assert.equal(field.value, "**text**");
      await ui.dispatch("keydown", { key: "s", ...rejected });
      await ui.dispatch("keydown", { key: "s", ...expected, defaultPrevented: true });
      assert.equal(ui.calls.length, 0);
    } finally { ui.unmount(); }
  }
});

test("typing and directional deletion group within time, size and caret boundaries", async t => {
  let now = 0;
  t.mock.method(performance, "now", () => now);
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "aaaa");
  field.setSelectionRange(1, 1, "none");
  editInput(field, "insertText", "aaaaa", 2);
  now += 200;
  editInput(field, "insertText", "aaaaaa", 3);
  now += 751;
  editInput(field, "insertText", "aaabaaa", 4);
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  assert.equal(field.value, "aaaaaa");
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  assert.equal(field.value, "aaaa");

  field.setSelectionRange(2, 2, "none");
  editInput(field, "deleteContentBackward", "aaa", 1);
  editInput(field, "deleteContentBackward", "aa", 0);
  editInput(field, "deleteContentForward", "a", 0);
  editInput(field, "deleteContentForward", "", 0);
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  assert.equal(field.value, "aa");
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  assert.equal(field.value, "aaaa");
  assert.equal(field.selectionStart, 2);

  for (let i = 1; i <= 129; i++) {
    editInput(field, "insertText", "aa" + "x".repeat(i) + "aa", 2 + i);
  }
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  assert.equal(field.value, "aa" + "x".repeat(128) + "aa");
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  assert.equal(field.value, "aaaa");
  editInput(field, "insertText", "aaxaa", 3);
  editorKey(field, "ArrowLeft", "ArrowLeft", { metaKey: false });
  field.setSelectionRange(2, 2, "none");
  editInput(field, "insertText", "aayxaa", 3);
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  assert.equal(field.value, "aaxaa");
});

test("IME commit order and cancellation preserve a single composition transaction", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "base");
  field.setSelectionRange(4, 4, "none");
  editInput(field, "insertText", "base!", 5);
  for (const order of ["before", "after", "late plain", "late plain without data", "cancel"]) {
    field.props.onCompositionstart();
    editInput(field, "insertCompositionText", "base!と", 6, { isComposing: true });
    assert.equal(editorKey(field, "z", "KeyZ", { isComposing: true }), true);
    assert.equal(editorKey(field, "Process", "KeyZ", { keyCode: 229 }), true);
    assert.equal(historyInput(field, "historyUndo").defaultPrevented, true);
    const native = historyInput(field, "historyUndo", { cancelable: false });
    field.value = "competing mutation";
    field.props.onInput(native);
    assert.equal(field.value, "base!と");
    assert.equal(field.selectionStart, 6);

    const plain = order.startsWith("late plain");
    const complete = () => editInput(field, plain ? "insertText" : "insertFromComposition",
      "base!東京", 7, { data: order.endsWith("without data") ? null : "東京" });
    if (order === "before") complete();
    if (order === "cancel") editInput(field, "deleteCompositionText", "base!", 5);
    field.props.onCompositionend({ target: field, data: order === "cancel" ? "" : "東京" });
    if (order === "after" || plain) complete();
    assert.equal(editorKey(field, "z", "KeyZ"), true);
    assert.equal(field.value, order === "cancel" ? "base" : "base!");
    assert.equal(editorKey(field, "Z", "KeyZ", { shiftKey: true }), true);
    assert.equal(field.value, order === "cancel" ? "base!" : "base!東京");
    if (order !== "cancel") assert.equal(editorKey(field, "z", "KeyZ"), true);
  }
  assert.equal(ui.calls.length, 0);
});

test("palette keyboard focus, selection, native history events and redo branching", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const field = await editableNote(ui, "first 🧭\nkeep  ");
  field.setSelectionRange(0, 8, "backward");
  field.scrollTop = 12;
  const commands = ui.button("Commands");
  const bold = () => ui.nodes().find(node => node.props["aria-keyshortcuts"] === "Meta+B");
  assert.equal(editorKey(field, "b", "KeyB", { target: commands }), false);
  assert.equal(editorKey(field, "P", "KeyP", { shiftKey: true }), true);
  await nextTick();
  assert.equal(commands.props["aria-expanded"], true);
  assert.match(ui.focused.props["aria-keyshortcuts"], /Meta\+1/);
  assert.match(ui.nodes().find(node => node.tag === "main").props.class, /keyboard-focus/);
  assert.equal(editorKey(field, "Escape", "Escape", { target: ui.focused }), true);
  await nextTick();
  assert.equal(commands.props["aria-expanded"], false);
  assert.equal(ui.focused, field);
  assert.equal(ui.button("Undo").props.disabled, true);
  await commands.props.onClick();
  await nextTick();
  bold().props.onClick();
  await nextTick();
  assert.equal(field.value, "**first 🧭**\nkeep  ");
  assert.deepEqual([field.selectionStart, field.selectionEnd, field.selectionDirection, field.scrollTop],
    [2, 10, "backward", 12]);

  field.props.onBeforeinput({
    target: field, isTrusted: true, inputType: "historyUndo", cancelable: true,
    preventDefault() { this.prevented = true; },
  });
  await nextTick();
  assert.equal(field.value, "first 🧭\nkeep  ");
  assert.deepEqual([field.selectionStart, field.selectionEnd, field.selectionDirection, field.scrollTop],
    [0, 8, "backward", 12]);
  assert.equal(ui.protectClose(), false);

  field.props.onBeforeinput({ target: field, isTrusted: true, inputType: "historyRedo", cancelable: false });
  field.value = "browser history must be replaced";
  field.props.onInput({ target: field, isTrusted: true, inputType: "historyRedo" });
  assert.equal(field.value, "**first 🧭**\nkeep  ");
  assert.equal(editorKey(field, "z", "KeyZ"), true);
  field.props.onBeforeinput({ inputType: "insertFromPaste" });
  field.value = "paste\nkeep  ";
  field.setSelectionRange(5, 5, "none");
  field.props.onInput({ target: field, inputType: "insertFromPaste" });
  await nextTick();
  assert.equal(ui.button("Redo").props.disabled, true);
  ui.button("Undo").props.onClick();
  await nextTick();
  assert.equal(field.value, "first 🧭\nkeep  ");
  assert.deepEqual([field.selectionStart, field.selectionEnd, field.selectionDirection], [0, 8, "backward"]);
  assert.equal(ui.calls.length, 0);
});
