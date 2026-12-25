import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { renderedText, mount, selection, editableNote, splitChoice, macKeys, linuxKeys, editorKey, historyInput, editInput } from "./renderer-harness.mjs";

test("nested draft previews inert source and keyboard Save stays bound to its exact tab", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const left = "A /Shared.md";
  const right = "A/Shared.md";
  const original = "\uFEFF# Before\r\n\tKeep  ";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [left, right]));
  await picking;

  async function load(label, path, content, revision) {
    const pending = ui.button(label).props.onClick();
    const request = ui.calls.shift();
    assert.equal(request.command, "read_note");
    assert.equal(request.args.path, path);
    request.resolve({ session: "1", path, content, revision });
    await pending;
  }

  await load(left, left, original, "left");
  await load(right, right, original, "right");
  await ui.button("Edit Source").props.onClick();
  const textarea = ui.nodes().find(node => node.tag === "textarea");
  const value = "# 改訂 🧭\n\t<img src=remote>  ";
  textarea.props.onCompositionstart();
  textarea.props.onInput({ target: { value } });
  await ui.dispatch("keydown", { key: "s", metaKey: true, isComposing: true });
  assert.equal(ui.calls.length, 0);
  textarea.props.onCompositionend({ target: { value } });
  await nextTick();
  const preview = ui.nodes().find(node => node.props["aria-label"] === "Live preview");
  assert.ok(renderedText(preview).includes("改訂 🧭"));
  assert.ok(renderedText(preview).includes("<img src=remote>"));
  assert.ok(!ui.nodes().some(node => node.tag === "img"));
  let prevented = false;
  await ui.dispatch("keydown", { key: "s", ...macKeys, preventDefault() { prevented = true; } });
  assert.ok(prevented);
  const save = ui.calls.shift();
  assert.deepEqual(save.args, {
    session: "1", path: right, revision: "right", source: "\uFEFF# 改訂 🧭\r\n\t<img src=remote>  ",
  });
  const tab = ui.button("Switch to " + left);
  assert.equal(tab.props.disabled, false);
  assert.equal(ui.button("Close tab " + right).props.disabled, true);
  await load("Switch to " + left, left, original, "latest-left");
  await ui.button("Edit Source").props.onClick();
  const leftDraft = ui.nodes().find(node => node.tag === "textarea");
  const leftValue = "# 左 🧭";
  leftDraft.props.onInput({ target: { value: leftValue } });
  leftDraft.setSelectionRange(2, 3, "backward");
  leftDraft.scrollTop = 42;
  await nextTick();
  assert.equal(ui.focused === leftDraft, true);
  save.resolve({ ...save.args, outcome: "committed" });
  await new Promise(setImmediate);
  const reread = ui.calls.shift();
  assert.equal(reread.args.path, right);
  assert.equal(reread.args.recover, "right");
  reread.resolve({ session: "1", path: right, revision: "new", content: save.args.source });
  await new Promise(setImmediate);
  assert.equal(ui.focused === leftDraft, true);
  assert.equal(leftDraft.props.value, leftValue);
  assert.deepEqual([leftDraft.selectionStart, leftDraft.selectionEnd, leftDraft.selectionDirection, leftDraft.scrollTop],
    [2, 3, "backward", 42]);
  assert.equal(ui.protectClose(), true);
  await load("Switch to " + right, right, save.args.source, "right-refreshed");
  assert.ok(ui.nodes().some(node => node.text === "Saved"));
  assert.equal(ui.protectClose(), true, "closing checks the background draft");
  assert.equal(ui.button("Open Notebook").props.disabled, true);
  assert.equal(ui.button("Close tab " + left).props.disabled, true);
  await ui.button("Switch to " + left).props.onClick();
  const returned = ui.nodes().find(node => node.tag === "textarea");
  assert.equal(returned.props.value, leftValue);
  assert.deepEqual([returned.selectionStart, returned.selectionEnd, returned.selectionDirection, returned.scrollTop],
    [2, 3, "backward", 42]);
  ui.button("Undo").props.onClick();
  await nextTick();
  assert.equal(returned.value, "# Before\n\tKeep  ");
  ui.button("Redo").props.onClick();
  await nextTick();
  assert.equal(returned.value, leftValue);
  const savingLeft = ui.button("Save").props.onClick();
  const leftSave = ui.calls.shift();
  assert.deepEqual(leftSave.args, {
    session: "1", path: left, revision: "latest-left", source: "\uFEFF" + leftValue,
  });
  leftSave.resolve({ ...leftSave.args, outcome: "committed" });
  await new Promise(setImmediate);
  const leftRead = ui.calls.shift();
  leftRead.resolve({ session: "1", path: left, revision: "left-saved", content: leftSave.args.source });
  await savingLeft;
  assert.equal(ui.protectClose(), false);
  assert.equal(ui.button("Switch to " + left).props["aria-current"], "true");
  assert.equal(ui.button("Switch to " + right).props["aria-current"], undefined);
  await ui.button("Close tab " + right).props.onClick();
  assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Switch to " + right));
  assert.equal(ui.focused, ui.button("Switch to " + left));
  assert.equal(ui.calls.length, 0);
});

test("both split drafts stay editable and a delayed save cannot alter the byte-identical sibling", async t => {
  const ui = mount("MacIntel", true);
  t.after(() => ui.unmount());
  const a = "A/Shared.md";
  const b = "A /Shared.md";
  const original = "\uFEFF# Same 🧭\r\n\tKeep  ";
  const disk = new Map([[a, original], [b, original]]);
  const choose = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [a, b]));
  await choose;
  async function load(button, path, revision) {
    const opening = button.props.onClick();
    const read = ui.calls.shift();
    assert.equal(read.command, "read_note");
    assert.equal(read.args.path, path);
    read.resolve({ session: "1", path, revision, content: disk.get(path) });
    await opening;
  }

  await load(ui.button(b), b, "b-old");
  await load(ui.button(a), a, "a");
  await load(await splitChoice(ui, a, b), b, "b");
  const primary = ui.nodes().find(node => node.props.class === "active-note");
  const beside = ui.nodes().find(node => node.props.class === "beside-note");
  const control = (pane, label) => ui.nodes().find(node => {
    if (node.tag !== "button" || node.text.trim() !== label) return false;
    for (let parent = node.parent; parent; parent = parent.parent) if (parent === pane) return true;
    return false;
  });
  await control(primary, "Edit Source").props.onClick();
  await control(beside, "Edit Source").props.onClick();
  const field = id => ui.nodes().find(node => node.tag === "textarea" && node.props.id === id);
  const first = field("source-draft");
  const second = field("beside-source-draft");
  assert.ok(first && second);
  assert.deepEqual(ui.menuStates.at(-1).history, { undo: false, redo: false });
  assert.equal(first.props.value, second.props.value);
  first.setSelectionRange(1, 3, "forward");
  first.scrollTop = 12;
  second.setSelectionRange(2, 4, "backward");
  second.scrollTop = 27;
  async function selectTab(path) {
    const tab = ui.button("Switch to " + path);
    tab.focus();
    await tab.props.onClick();
  }
  await selectTab(b);
  assert.ok(ui.focused === second);
  assert.equal(field("source-draft"), first);
  await selectTab(a);
  assert.ok(ui.focused === first);
  assert.deepEqual([first.selectionStart, first.selectionEnd, first.selectionDirection, first.scrollTop],
    [1, 3, "forward", 12]);
  assert.deepEqual([second.selectionStart, second.selectionEnd, second.selectionDirection, second.scrollTop],
    [2, 4, "backward", 27]);
  assert.equal(ui.calls.length, 0, "selecting a bound tab reuses its surface and revision");

  const aOriginal = first.value;
  first.setSelectionRange(6, 6, "none");
  editInput(first, "insertText", "# Same!? 🧭\n\tKeep  ", 8);
  const aTyped = first.value;
  const beforeFormat = ui.menuStates.at(-1).generation;
  first.setSelectionRange(2, 6, "forward");
  assert.equal(editorKey(first, "b", "KeyB"), true);
  const aFormatted = first.value;
  ui.menuAction(beforeFormat);
  assert.equal(first.value, aFormatted, "an intervening edit retires the prior menu state");
  second.focus();
  assert.equal(editorKey(second, "(", "Digit9", { shiftKey: true }), true);
  first.focus();
  await nextTick();
  const bFormatted = "- [ ] # Same 🧭\n\tKeep  ";
  assert.equal(second.value, bFormatted);

  const primaryMenu = ui.menuStates.at(-1);
  assert.deepEqual(primaryMenu?.history, { undo: true, redo: false });
  ui.menuAction(primaryMenu.generation);
  ui.menuAction(primaryMenu.generation);
  assert.equal(first.value, aTyped, "a duplicated delivery undoes only one transaction");
  assert.equal(second.value, bFormatted);
  const redoMenu = ui.menuStates.at(-1);
  assert.deepEqual(redoMenu.history, { undo: true, redo: true });
  ui.menuAction(redoMenu.generation, true);
  assert.equal(first.value, aFormatted);

  const beforeSwitch = ui.menuStates.at(-1).generation;
  second.focus();
  ui.menuAction(beforeSwitch);
  assert.equal(first.value, aFormatted);
  assert.equal(second.value, bFormatted);
  const besideMenu = ui.menuStates.at(-1);
  ui.menuAction(besideMenu.generation);
  assert.equal(second.value, aOriginal);
  ui.menuAction(ui.menuStates.at(-1).generation, true);
  assert.equal(second.value, bFormatted);
  assert.equal(first.value, aFormatted);
  const beforeBlur = ui.menuStates.at(-1).generation;
  control(beside, "Commands").focus();
  assert.equal(ui.menuStates.at(-1).history, null);
  second.focus();
  ui.menuAction(beforeBlur);
  assert.equal(second.value, bFormatted, "refocusing the same textarea retires the old menu");
  first.focus();

  for (const isTrusted of [false, true]) {
    const stale = historyInput(second, "historyUndo", { isTrusted });
    assert.equal(stale.defaultPrevented, true);
    const pending = historyInput(second, "historyUndo", { isTrusted, cancelable: false });
    second.value = "native sibling mutation";
    second.props.onInput(pending);
    assert.equal(second.value, bFormatted);
    assert.equal(first.value, aFormatted);
    assert.equal(ui.focused, first);
  }
  const synthetic = historyInput(first, "historyUndo", { isTrusted: false });
  assert.equal(synthetic.defaultPrevented, true);
  first.value = "unpaired native mutation";
  first.props.onInput({ target: first, inputType: "historyUndo", isTrusted: true });
  assert.equal(first.value, aFormatted);
  assert.equal(editorKey(first, "z", "KeyZ"), true);
  assert.equal(first.value, aTyped);
  assert.equal(editorKey(first, "z", "KeyZ"), true);
  assert.equal(first.value, aOriginal);
  for (const expected of [aTyped, aFormatted]) {
    assert.equal(editorKey(first, "Z", "KeyZ", { shiftKey: true }), true);
    assert.equal(first.value, expected);
    assert.equal(second.value, bFormatted);
  }
  assert.equal(ui.calls.length, 0, "keyboard replay never saves");
  assert.equal(editorKey(first, "z", "KeyZ"), true);
  assert.equal(editorKey(first, "z", "KeyZ"), true);
  await nextTick();
  const retiredShortcut = second.parent.parent.parent.props.onKeydown;
  const retiredSave = control(beside, "Save").props.onClick;
  second.setSelectionRange(2, 4, "backward");

  first.props.onInput({ target: { value: "# 観測 🧭\n\tKeep  " } });
  await ui.dispatch("keydown", { key: "s", metaKey: true, preventDefault() {} });
  const save = ui.calls.shift();
  assert.equal(save.command, "save_note");
  assert.deepEqual(save.args, {
    session: "1", path: a, revision: "a", source: "\uFEFF# 観測 🧭\r\n\tKeep  ",
  });
  assert.deepEqual(ui.menuStates.at(-1).history, { undo: false, redo: false });
  ui.menuAction(ui.menuStates.at(-1).generation);
  assert.equal(first.value, "# 観測 🧭\n\tKeep  ");
  await selectTab(b);
  assert.ok(ui.focused === second);
  second.props.onCompositionstart();
  assert.deepEqual(ui.menuStates.at(-1).history, { undo: false, redo: false });
  ui.menuAction(ui.menuStates.at(-1).generation);
  assert.equal(second.value, bFormatted);
  const bDraft = "# 左 e\u0301\n\tKeep  ";
  second.props.onInput({ target: { value: bDraft } });
  await ui.dispatch("keydown", { key: "s", ...macKeys });
  assert.equal(ui.calls.length, 0);
  disk.set(save.args.path, save.args.source);
  save.resolve({ ...save.args, outcome: "committed" });
  await new Promise(setImmediate);
  const reread = ui.calls.shift();
  assert.equal(reread.command, "read_note");
  assert.equal(reread.args.path, a);
  assert.equal(reread.args.recover, "a");
  reread.resolve({ session: "1", path: a, revision: "a-saved", content: disk.get(a) });
  await new Promise(setImmediate);

  assert.equal(disk.get(b), original);
  assert.equal(disk.get(a), save.args.source);
  assert.equal(field("source-draft"), undefined);
  assert.equal(field("beside-source-draft"), second);
  assert.ok(ui.focused === second);
  assert.equal(second.props.value, bDraft);
  assert.deepEqual([second.selectionStart, second.selectionEnd, second.selectionDirection, second.scrollTop],
    [2, 4, "backward", 27]);
  assert.equal(control(beside, "Save").props.disabled, true, "A's completion leaves B composing");
  second.props.onCompositionend({ target: { value: bDraft + "途中" } });
  second.props.onInput({ target: { value: bDraft }, inputType: "insertFromComposition" });
  await nextTick();
  assert.equal(ui.protectClose(), true);
  assert.equal(ui.button("Open Notebook").props.disabled, true);

  const beforeClose = ui.menuStates.at(-1).generation;
  await control(beside, "Close split").props.onClick();
  assert.ok(ui.focused === ui.button("Switch to " + b));
  assert.equal(field("beside-source-draft"), undefined);
  assert.equal(ui.menuStates.at(-1).history, null);
  ui.menuAction(beforeClose);
  assert.equal(ui.protectClose(), true);
  await (await splitChoice(ui, a, b)).props.onClick();
  const restored = field("beside-source-draft");
  assert.ok(ui.focused === restored);
  assert.equal(restored.props.value, bDraft);
  assert.deepEqual([restored.selectionStart, restored.selectionEnd, restored.selectionDirection, restored.scrollTop],
    [2, 4, "backward", 27]);
  assert.equal(ui.calls.length, 0, "reopening the split does not replace B's draft revision");

  const reopenedBeside = ui.nodes().find(node => node.props.class === "beside-note");
  retiredShortcut({
    key: "b", code: "KeyB", target: second, metaKey: true, ctrlKey: false, shiftKey: false,
    preventDefault() {},
  });
  second.props.onInput({ target: { value: "retired field" } });
  const retiredSaveResult = retiredSave();
  assert.equal(ui.calls.length, 0);
  await retiredSaveResult;
  control(reopenedBeside, "Undo").props.onClick();
  await nextTick();
  assert.equal(restored.value, bFormatted, "one undo removes the whole composition after remount");
  control(reopenedBeside, "Undo").props.onClick();
  await nextTick();
  assert.equal(restored.value, "# Same 🧭\n\tKeep  ");
  assert.equal(control(reopenedBeside, "Undo").props.disabled, true);
  control(reopenedBeside, "Redo").props.onClick();
  control(reopenedBeside, "Redo").props.onClick();
  await nextTick();
  assert.equal(restored.value, bDraft);

  await selectTab(b);
  assert.ok(ui.focused === restored);
  let prevented = false;
  await ui.dispatch("keydown", { key: "s", ...macKeys, preventDefault() { prevented = true; } });
  assert.equal(prevented, true);
  const saveB = ui.calls.shift();
  assert.deepEqual(saveB.args, { session: "1", path: b, revision: "b", source: "\uFEFF# 左 e\u0301\r\n\tKeep  " });
  saveB.resolve({ ...saveB.args, outcome: "busy" });
  await new Promise(setImmediate);
  assert.equal(restored.props.value, bDraft);
  await ui.button("Discard changes").props.onClick();
  assert.equal(ui.protectClose(), false);
});

test("a closed split read cannot replace a later primary read of that tab", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const a = "A/Shared.md";
  const b = "A /Shared.md";
  const choosing = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [a, b]));
  await choosing;
  for (const path of [b, a]) {
    const opening = ui.button(path).props.onClick();
    ui.calls.shift().resolve({ session: "1", path, revision: path, content: "# Same" });
    await opening;
  }

  const split = (await splitChoice(ui, a, b)).props.onClick();
  const slow = ui.calls.shift();
  await nextTick();
  await ui.button("Close split").props.onClick();
  const opening = ui.button("Switch to " + b).props.onClick();
  const current = ui.calls.shift();
  assert.equal(current.args.path, b);
  assert.equal(slow.args.path, b);
  assert.ok(current.args.order > slow.args.order);
  current.resolve({ session: "1", path: b, revision: "current", content: "# Current" });
  await opening;
  await ui.button("Edit Source").props.onClick();
  const field = ui.nodes().find(node => node.tag === "textarea");
  field.props.onInput({ target: { value: "# Current draft" } });
  slow.resolve({ session: "1", path: b, revision: "old", content: "# Same" });
  await split;
  assert.equal(ui.nodes().filter(node => node.tag === "textarea").length, 1);
  assert.equal(field.props.value, "# Current draft");
  assert.ok(ui.focused === field);

  const saving = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  assert.deepEqual(save.args, { session: "1", path: b, revision: "current", source: "# Current draft" });
  save.resolve({ ...save.args, outcome: "precommit_failure" });
  await saving;
  assert.equal(field.props.value, "# Current draft");
  await ui.button("Discard changes").props.onClick();
  assert.equal(ui.protectClose(), false);
});

test("invalidating a background save preserves both drafts until each is discarded", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const left = await editableNote(ui, "first");
  left.props.onInput({ target: { value: "first draft" } });
  const saving = ui.button("Save").props.onClick();
  const save = ui.calls.shift();
  const opening = ui.button("B.md").props.onClick();
  const read = ui.calls.shift();
  assert.equal(read.args.path, "B.md");
  read.resolve({ session: "1", path: "B.md", revision: "second", content: "second" });
  await opening;
  await ui.button("Edit Source").props.onClick();
  const right = ui.nodes().find(node => node.tag === "textarea");
  right.props.onInput({ target: { value: "second draft" } });
  save.resolve({ ...save.args, outcome: "invalidated" });
  await saving;
  assert.equal(ui.focused === right, true);
  assert.equal(right.props.value, "second draft");
  assert.equal(ui.button("Save").props.disabled, true);
  await ui.button("Discard changes").props.onClick();
  await nextTick();
  assert.equal(ui.nodes().find(node => node.tag === "textarea").props.value, "first draft");
  assert.equal(ui.button("Open Notebook").props.disabled, true);
  assert.equal(ui.protectClose(), true);
  await ui.button("Discard changes").props.onClick();
  await nextTick();
  assert.ok(ui.nodes().some(node => node.text === "Notebook unavailable"));
  assert.equal(ui.protectClose(), false);
});

test("Split picker filters listed paths, selects an unopened duplicate, and routes Fedora history to either pane", async t => {
  const ui = mount("Linux x86_64");
  t.after(() => ui.unmount());
  const other = "Deep /A.md";
  const primary = await editableNote(ui, "left", other);
  const trigger = ui.button("Actions for A.md");
  async function showPicker() {
    trigger.focus();
    await trigger.props.onClick();
    const split = ui.button("Split");
    assert.equal(ui.focused, split);
    await split.props.onClick();
    const input = ui.nodes().find(node => node.props.id === "split-note-filter");
    assert.equal(ui.focused, input);
    return input;
  }

  const input = await showPicker();
  assert.ok(ui.nodes().every(node => node.props["aria-label"] !== "Split with A.md"));
  input.props.onInput({ target: { value: "no matches" } });
  await nextTick();
  assert.ok(ui.nodes().some(node => node.text === "No matching notes."));
  assert.equal(ui.calls.length, 0);
  input.parent.parent.props.onKeydown({ key: "Escape", preventDefault() {} });
  await nextTick();
  assert.equal(ui.focused, trigger);
  assert.equal(trigger.props["aria-expanded"], false);

  const filter = await showPicker();
  filter.props.onInput({ target: { value: "dEEP /a" } });
  await nextTick();
  const split = ui.button("Split with " + other).props.onClick();
  const read = ui.calls.shift();
  assert.equal(read.command, "read_note");
  assert.equal(read.args.path, other);
  await nextTick();
  assert.equal(ui.focused.props["aria-label"], other);
  read.resolve({ session: "1", path: other, revision: "second", content: "right" });
  await split;
  assert.ok(ui.button("Switch to " + other));
  const beside = ui.nodes().find(node => node.props.class === "beside-note");
  assert.ok(beside.children.some(node => node.props.class === "breadcrumbs" && renderedText(node).includes("Deep ")));
  await ui.button("Edit Source").props.onClick();
  const second = ui.nodes().find(node => node.props.id === "beside-source-draft");
  for (const [field, text] of [[primary, "left"], [second, "right"]]) {
    field.focus();
    field.setSelectionRange(0, text.length, "backward");
    assert.equal(editorKey(field, "b", "KeyB", linuxKeys), true);
  }
  for (const [field, sibling, text, siblingText] of [
    [primary, second, "left", "**right**"], [second, primary, "right", "**left**"],
  ]) {
    field.focus();
    assert.equal(editorKey(field, "z", "KeyZ", linuxKeys), true);
    assert.equal(field.value, text);
    assert.equal(sibling.value, siblingText);
    assert.equal(editorKey(field, "Z", "KeyZ", { ...linuxKeys, shiftKey: true }), true);
    assert.equal(field.value, "**" + text + "**");
    assert.equal(sibling.value, siblingText);
  }
  assert.equal(ui.calls.length, 0);
});

test("Split picker prioritizes an exact root path after 50 substring matches", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const nested = Array.from({ length: 50 }, (_, index) => `A${String(index).padStart(2, "0")}/Shared.md`);
  const root = "Shared.md";
  const current = "Current.md";
  const choosing = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [...nested, current, root]));
  await choosing;
  const opening = ui.button(current).props.onClick();
  ui.calls.shift().resolve({ session: "1", path: current, content: "current" });
  await opening;
  await ui.button("Actions for " + current).props.onClick();
  await ui.button("Split").props.onClick();
  const input = ui.nodes().find(node => node.props.id === "split-note-filter");
  input.props.onInput({ target: { value: root } });
  await nextTick();
  const results = ui.nodes().filter(node => node.props["aria-label"]?.startsWith("Split with "));
  assert.deepEqual(results.map(node => node.props["aria-label"]),
    [root, ...nested.slice(0, 49)].map(path => "Split with " + path));
  assert.ok(ui.nodes().some(node => node.text === "Showing the first 50 notes. Refine your search for more."));

  const splitting = results[0].props.onClick();
  const read = ui.calls.shift();
  assert.equal(read.command, "read_note");
  assert.equal(read.args.path, root);
  read.resolve({ session: "1", path: root, content: "root" });
  await splitting;
  assert.ok(ui.button("Switch to " + root));
});

test("closing a new Split read and replacing the Notebook retires old picker actions and replies", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const choosing = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("old", ["A.md", "B.md"]));
  await choosing;
  const opening = ui.button("A.md").props.onClick();
  ui.calls.shift().resolve({ session: "old", path: "A.md", content: "original" });
  await opening;
  await ui.button("Actions for A.md").props.onClick();
  await ui.button("Split").props.onClick();
  const oldAction = ui.button("Split with B.md").props.onClick;
  const splitting = oldAction();
  const read = ui.calls.shift();
  await nextTick();
  await ui.button("Close split").props.onClick();

  const replacing = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("new", ["A.md", "B.md"]));
  await replacing;
  const current = ui.button("A.md").props.onClick();
  ui.calls.shift().resolve({ session: "new", path: "A.md", content: "current" });
  await current;
  await oldAction();
  read.resolve({ session: "old", path: "B.md", content: "late" });
  await splitting;
  assert.equal(ui.calls.length, 0);
  assert.ok(ui.nodes().every(node => node.props.class !== "beside-note" && node.text !== "late"));
});
