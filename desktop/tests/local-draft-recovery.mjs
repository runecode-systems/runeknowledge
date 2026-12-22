import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { mount, selection, editInput, macKeys, linuxKeys, splitChoice } from "./renderer-harness.mjs";

const original = "\uFEFFfirst\r\noriginal  ";
const source = "\uFEFFfirst\r\nrecovered 🧭  ";
const version = (revision, token, draft = null) => ({ status: "ready", revision, token, draft });
const offered = (matchesBase = true) => ({ original, source, matchesBase });
const changedNotice = "The note changed on disk. Review both versions.";
const turn = () => new Promise(setImmediate);
const field = ui => ui.nodes().find(node => node.tag === "textarea");

function command(ui, name) {
  const call = ui.calls.shift();
  assert.equal(call?.command, name);
  return call;
}

async function reopen(ui, recovery, content = original, revision = "fresh", paths = ["A.md"]) {
  const picking = ui.button("Open Notebook").props.onClick();
  command(ui, "choose_notebook").resolve(selection("2", paths));
  await picking;
  const reading = ui.button("A.md").props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision, content, recovery });
  await reading;
  await nextTick();
}

async function recover(ui, recovery, content = original, revision = "verified") {
  const opening = ui.button(recovery.draft.matchesBase ? "Recover draft" : "Review both versions").props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision, content, recovery });
  await opening;
  await turn();
}

test("restart offers explicit recovery and guarded Save clears only after exact reread", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()));
  assert.equal(field(ui), undefined);
  assert.ok(ui.nodes().some(node => node.text === "An unsaved Markdown draft is available on this device."));
  assert.ok(!ui.nodes().some(node => node.text === changedNotice));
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
  assert.equal(ui.calls.length, 0);
});

for (const [change, replacement] of [
  ["source with a published Ink reference", { ...offered(false),
    source: source + "\r\n\r\n![Ink](rkn-sketch-bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb.svg)\r\n" }],
  ["editing base with identical source", { ...offered(false), original: "\uFEFFA different editing base\r\n" }],
]) {
  test(`confirmed Save keeps a draft with a reused token and changed ${change}`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    await reopen(ui, version("fresh", "d4", offered()), original, "fresh", ["A.md", "B.md"]);
    await recover(ui, version("verified", "d4", offered()));

    const opening = (await splitChoice(ui, "A.md", "B.md")).props.onClick();
    command(ui, "read_note").resolve({ session: "2", path: "B.md", revision: "beside",
      content: "B base", recovery: version("beside", "a0") });
    await opening;
    await ui.button("Edit Source").props.onClick();
    const besideEditor = ui.nodes().find(node => node.props.id === "beside-source-draft");
    editInput(besideEditor, "insertText", "B draft", 7);
    await turn();
    const checkpoint = command(ui, "update_draft");
    assert.deepEqual(checkpoint.args, { session: "2", path: "B.md", revision: "beside",
      token: "a0", source: "B draft" });
    checkpoint.resolve("d5");
    await turn();
    const primary = ui.nodes().find(node => node.props.class === "active-note");
    const saving = ui.nodes().find(node => node.tag === "button" && node.text === "Save"
      && primary.contains(node)).props.onClick();
    const save = command(ui, "save_note");
    assert.deepEqual(save.args, { session: "2", path: "A.md", revision: "verified", source });
    save.resolve({ ...save.args, outcome: "committed" });
    await turn();
    const latest = { session: "2", path: "A.md", revision: "after", content: source,
      recovery: version("after", "d4", replacement) };
    command(ui, "read_note").resolve(latest);
    await turn();
    assert.deepEqual(ui.calls.map(call => call.command), []);
    await saving;
    assert.ok(ui.nodes().some(node => node.text === "Saved. The local recovery copy was kept."));
    assert.equal(besideEditor.value, "B draft");
    assert.equal(besideEditor.isConnected, true);
    assert.equal(ui.protectClose(), false);
    const closing = ui.requestClose();
    const validation = command(ui, "close_with_drafts");
    assert.deepEqual(validation.args.checkpoints, [
      { session: "2", path: "B.md", revision: "beside", token: "d5", source: "B draft" },
    ]);
    validation.reject("draft_conflict");
    await turn();
    command(ui, "cancel_draft_close").resolve(true);
    await closing;

    const reviewing = ui.button("Review both versions").props.onClick();
    command(ui, "read_note").resolve(latest);
    await reviewing;
    await turn();
    const compared = ui.nodes().find(node => node.tag === "textarea" && primary.contains(node));
    assert.equal(compared.value, replacement.source.slice(1).replaceAll("\r\n", "\n"));
    assert.equal(compared.props.readonly, true);
    assert.equal(ui.calls.length, 0);
  });
}

test("changed original opens a copyable comparison and discard waits for acknowledgement", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("comparison", "d4", offered(false)), "External\r\nchange\n", null);
  assert.equal(field(ui), undefined);
  assert.ok(ui.nodes().some(node => node.text === changedNotice));
  assert.equal(ui.calls.length, 0);
  await recover(ui, version("verified", "d4", offered(false)), "External\r\nchange\n", null);
  assert.equal(ui.calls.length, 0);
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
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision: null,
    content: "External\r\nchange\n", recovery: version("reread", "d4", offered(false)) });
  await turn();
  const discard = command(ui, "update_draft");
  assert.equal(discard.args.token, "d4");
  assert.equal(discard.args.revision, "reread");
  assert.equal(discard.args.source, null);
  discard.resolve("a5");
  await turn();
  assert.equal(field(ui), undefined);
});

for (const beside of [false, true]) {
  test(`changed draft offers in the ${beside ? "beside" : "primary"} pane revalidate before exposing either draft`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const path = beside ? "B.md" : "A.md";
    const changed = { session: "2", path, revision: "changed", content: "External change",
      recovery: version("changed", "d4", offered(false)) };
    if (beside) {
      await reopen(ui, version("fresh", "a0"), original, "fresh", ["A.md", path]);
      const opening = (await splitChoice(ui, "A.md", path)).props.onClick();
      command(ui, "read_note").resolve(changed);
      await opening;
    } else {
      await reopen(ui, changed.recovery, changed.content, changed.revision);
    }
    await nextTick();
    assert.ok(ui.nodes().some(node => node.text === changedNotice));
    assert.ok(ui.button("Discard saved draft"));
    assert.equal(ui.calls.length, 0);

    const reviewing = ui.button("Review both versions").props.onClick();
    const reread = command(ui, "read_note");
    assert.equal(reread.args.path, path);
    await nextTick();
    assert.equal(ui.button("Review both versions").props.disabled, true);
    assert.equal(ui.button("Discard saved draft").props.disabled, true);
    assert.equal(field(ui), undefined);
    assert.ok(!ui.nodes().some(node => node.text.includes("recovered 🧭")));
    const newer = { original: changed.content, source: "newer recovery", matchesBase: true };
    reread.resolve({ ...changed, recovery: version("changed", "d9", newer) });
    await reviewing;
    await turn();
    assert.equal(field(ui), undefined);
    assert.ok(!ui.nodes().some(node => node.text.includes("newer recovery") || node.text === changedNotice));
    assert.ok(ui.nodes().some(node => node.text === "The local draft changed or became unavailable. Review the current recovery options."));
    assert.equal(ui.calls.length, 0);

    const recovering = ui.button("Recover draft").props.onClick();
    command(ui, "read_note").resolve({ ...changed, recovery: { status: "unavailable" } });
    await recovering;
    await turn();
    assert.equal(field(ui), undefined);
    assert.ok(ui.nodes().some(node => node.text === "Local draft recovery is unavailable."));
    assert.ok(!ui.nodes().some(node => node.props["aria-label"] === "Local draft recovery"));
    assert.equal(ui.calls.length, 0);
  });
}

test("reviewing a changed draft opens a read-only comparison in the beside pane", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), original, "fresh", ["A.md", "B.md"]);
  const changed = { session: "2", path: "B.md", revision: "changed", content: "External change",
    recovery: version("changed", "d4", offered(false)) };
  const opening = (await splitChoice(ui, "A.md", "B.md")).props.onClick();
  command(ui, "read_note").resolve(changed);
  await opening;
  await nextTick();
  assert.equal(ui.calls.length, 0);

  const review = ui.button("Review both versions");
  review.focus();
  const reviewing = review.props.onClick();
  const reread = command(ui, "read_note");
  assert.equal(reread.args.path, "B.md");
  const currentSource = "Latest on-disk Markdown\r\n";
  reread.resolve({ ...changed, revision: "verified", content: currentSource,
    recovery: version("verified", "d4", offered(false)) });
  await reviewing;
  await turn();

  const primary = ui.nodes().find(node => node.props.class === "active-note");
  const beside = ui.nodes().find(node => node.props.class === "beside-note");
  assert.equal(primary.props["aria-label"], "A.md");
  assert.equal(beside.props["aria-label"], "B.md");
  const draft = ui.nodes().find(node => node.props.id === "beside-source-draft");
  assert.ok(draft && beside.contains(draft));
  assert.equal(draft.value, "first\nrecovered 🧭  ");
  assert.equal(draft.props.readonly, true);
  const diskSource = ui.nodes().find(node => node.tag === "pre" && node.props["aria-label"] === "Markdown source");
  assert.ok(beside.contains(diskSource));
  assert.equal(diskSource.text, currentSource);
  assert.ok(!ui.nodes().some(node => node.tag === "textarea" && primary.contains(node)));
  assert.equal(ui.button("Save").props.disabled, true);
  assert.equal(ui.focused, draft);
  assert.equal(ui.calls.length, 0);
});

test("close validates the exact acknowledged copy and preserves the editor if disk recovery changed", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()));
  await recover(ui, version("verified", "d4", offered()));
  const closing = ui.requestClose();
  const validation = command(ui, "close_with_drafts");
  assert.deepEqual(validation.args.checkpoints, [
    { session: "2", path: "A.md", revision: "verified", token: "d4", source },
  ]);
  await ui.requestClose();
  assert.equal(ui.calls.length, 0);
  validation.reject("draft_conflict");
  await turn();
  const cancel = command(ui, "cancel_draft_close");
  assert.deepEqual(cancel.args, { attempt: validation.args.attempt });
  cancel.resolve(true);
  await closing;
  assert.equal(field(ui).value, "first\nrecovered 🧭  ");
  assert.ok(ui.nodes().some(node => node.text === "Finish saving or discard your draft before closing."));
});

for (const outcome of ["stale", "unknown"]) {
  test(`${outcome} save discard refreshes read authorization while fencing newer draft tokens`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    await reopen(ui, version("fresh", "d4", offered()));
    await recover(ui, version("verified", "d4", offered()));
    const saving = ui.button("Save").props.onClick();
    const save = command(ui, "save_note");
    if (outcome === "unknown") save.reject(new Error("IPC disconnected"));
    else save.resolve({ ...save.args, outcome });
    await saving;
    const newer = { original: "on disk", source: "newer recovery", matchesBase: true };
    const note = { session: "2", path: "A.md", revision: "new", content: "on disk",
      recovery: version("new", "d9", newer) };
    ui.button("Discard changes").props.onClick();
    command(ui, "read_note").resolve(note);
    await turn();
    const discard = command(ui, "update_draft");
    assert.deepEqual(discard.args, { session: "2", path: "A.md", revision: "new", token: "d4", source: null });
    discard.reject("draft_conflict");
    await turn();
    assert.equal(field(ui).value, "first\nrecovered 🧭  ");
    ui.button("Close editor without clearing recovery").props.onClick();
    const latest = { ...note, revision: "latest", content: "latest on disk",
      recovery: version("latest", "d10", { ...newer, source: "latest recovery" }) };
    command(ui, "read_note").resolve(latest);
    await turn();
    assert.equal(field(ui), undefined);
    assert.ok(ui.button("Recover draft"));
    assert.equal(ui.calls.length, 0);
    await recover(ui, latest.recovery, latest.content, latest.revision);
    assert.equal(field(ui).value, "latest recovery");
  });
}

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
  assert.deepEqual(cleanup.args, { session: "2", path: "A.md", revision: "after", token: "a0", source: null });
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

for (const matching of [true, false]) {
  test(`stale-save reread can close only with the ${matching ? "owned" : "unchanged but replaced"} checkpoint identity`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    await reopen(ui, version("fresh", "d4", offered()));
    await recover(ui, version("verified", "d4", offered()));
    const saving = ui.button("Save").props.onClick();
    const save = command(ui, "save_note");
    save.resolve({ ...save.args, outcome: "stale" });
    await saving;

    const reread = ui.button("Reread original note").props.onClick();
    command(ui, "read_note").resolve({ session: "2", path: "A.md", revision: "fresh-disk", content: "changed",
      recovery: version("fresh-disk", matching ? "d4" : "d9", offered(false)) });
    await reread;
    assert.equal(ui.protectClose(), !matching);
    if (!matching) {
      await ui.requestClose();
      assert.equal(ui.calls.length, 0);
      return;
    }
    const closing = ui.requestClose();
    const validation = command(ui, "close_with_drafts");
    assert.deepEqual(validation.args.checkpoints, [
      { session: "2", path: "A.md", revision: "fresh-disk", token: "d4", source },
    ]);
    validation.reject("draft_busy");
    await turn();
    command(ui, "cancel_draft_close").resolve(true);
    await closing;
    editInput(field(ui), "insertText", "a later edit", 12);
    await turn();
    assert.equal(ui.calls.length, 0);
    assert.equal(field(ui).value, "a later edit");
    assert.equal(ui.protectClose(), true);
  });
}

test("a stale unchanged save cannot checkpoint an edit against the reread base", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), "base");
  await ui.button("Edit Source").props.onClick();
  const saving = ui.button("Save").props.onClick();
  const save = command(ui, "save_note");
  save.resolve({ ...save.args, outcome: "stale" });
  await saving;
  const reread = ui.button("Reread original note").props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision: "changed",
    content: "external change", sameBase: false, recovery: version("changed", "a0") });
  await reread;
  editInput(field(ui), "insertText", "my edit", 7);
  await turn();
  assert.equal(ui.calls.length, 0);
  assert.equal(field(ui).value, "my edit");
  assert.equal(ui.protectClose(), true);
});

for (const failure of ["unavailable inspection", "unknown write"]) {
  test(`an exact reread restores close eligibility after ${failure} only if the write was acknowledged`, async t => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const ui = mount();
    t.after(() => ui.unmount());
    await reopen(ui, version("fresh", "d4", offered()));
    await recover(ui, version("verified", "d4", offered()));
    if (failure === "unknown write") {
      editInput(field(ui), "insertText", "another edit", 12);
      await turn();
      command(ui, "update_draft");
      t.mock.timers.tick(2_000);
      await turn();
      editInput(field(ui), "insertText", "first\nrecovered 🧭  ", 19);
      await turn();
    }
    const saving = ui.button("Save").props.onClick();
    const save = command(ui, "save_note");
    save.resolve({ ...save.args, outcome: "stale" });
    await saving;
    for (const recovery of [{ status: "unavailable" }, version("exact", "d4", offered(false))]) {
      const reread = ui.button("Reread original note").props.onClick();
      command(ui, "read_note").resolve({ session: "2", path: "A.md", revision: "exact",
        content: "external change", sameBase: false, recovery });
      await reread;
      assert.equal(ui.protectClose(), recovery.status === "unavailable" || failure === "unknown write");
    }
  });
}

test("an exact stale-save reread allows close after checkpoint Busy and an unreadable reread", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()));
  await recover(ui, version("verified", "d4", offered()));
  editInput(field(ui), "insertText", "another edit", 12);
  await turn();
  for (const delay of [25, 75, 150]) {
    command(ui, "update_draft").reject("draft_busy");
    await turn();
    t.mock.timers.tick(delay);
    await turn();
  }
  command(ui, "update_draft").reject("draft_busy");
  await turn();
  assert.equal(ui.protectClose(), true);

  const saving = ui.button("Save").props.onClick();
  const save = command(ui, "save_note");
  save.resolve({ ...save.args, outcome: "stale" });
  await saving;

  const unreadable = ui.button("Reread original note").props.onClick();
  command(ui, "read_note").reject("read_failed");
  await unreadable;
  editInput(field(ui), "insertText", "first\nrecovered 🧭  ", 19);
  await turn();
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.protectClose(), true);

  const reread = ui.button("Reread original note").props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "A.md", revision: "exact",
    content: "external change", sameBase: false, recovery: version("exact", "d4", offered(false)) });
  await reread;
  assert.equal(ui.protectClose(), false);
  const closing = ui.requestClose();
  const validation = command(ui, "close_with_drafts");
  assert.deepEqual(validation.args.checkpoints, [
    { session: "2", path: "A.md", revision: "exact", token: "d4", source },
  ]);
  validation.resolve();
  await closing;
  assert.equal(ui.calls.length, 0);
});

test("explicit Busy retries the same checkpoint with the original token", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), "base");
  await ui.button("Edit Source").props.onClick();
  editInput(field(ui), "insertText", "draft", 5);
  await turn();
  const first = command(ui, "update_draft");
  first.reject("draft_busy");
  await turn();
  assert.equal(ui.calls.length, 0);
  t.mock.timers.tick(25);
  await turn();
  const retry = command(ui, "update_draft");
  assert.deepEqual(retry.args, first.args);
  retry.resolve("d1");
  await turn();
  assert.equal(ui.protectClose(), false);
});

test("a background editor's failed discard reread leaves the selected note open", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()), original, "fresh", ["A.md", "B.md"]);
  await recover(ui, version("verified", "d4", offered()));
  ui.button("Discard changes").props.onClick();
  await turn();
  command(ui, "update_draft").reject("draft_conflict");
  await turn();
  ui.button("Close editor without clearing recovery").props.onClick();
  const reread = command(ui, "read_note");
  const opening = ui.button("B.md").props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "B.md", revision: "b", content: "Selected note body" });
  await opening;
  reread.reject("draft_unavailable");
  await turn();
  assert.ok(ui.nodes().some(node => node.text.includes("Selected note body")));
  assert.ok(ui.button("Edit Source"));
  assert.equal(ui.calls.length, 0);
});

test("a lost close reply keeps editing paused until native cancellation is confirmed", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "d4", offered()));
  await recover(ui, version("verified", "d4", offered()));
  const closing = ui.requestClose();
  const validation = command(ui, "close_with_drafts");
  const pending = () => ui.nodes().find(node => node.tag === "main").props.inert;
  async function shortcut() {
    const event = new Event("keydown", { cancelable: true });
    Object.assign(event, { key: "s", ...(/Mac/.test(navigator.platform) ? macKeys : linuxKeys) });
    await ui.dispatch("keydown", event);
    assert.equal(event.defaultPrevented, true);
  }
  await nextTick();
  assert.equal(pending(), true);
  t.mock.timers.tick(10_000);
  await turn();
  const first = command(ui, "cancel_draft_close");
  assert.equal(first.args.attempt, validation.args.attempt);
  t.mock.timers.tick(10_000);
  await closing;
  assert.equal(pending(), true);
  await shortcut();
  assert.equal(ui.calls.length, 0);
  const retry = ui.button("Retry close cancellation").props.onClick();
  const cancel = command(ui, "cancel_draft_close");
  assert.deepEqual(cancel.args, first.args);
  cancel.resolve(true);
  await retry;
  validation.reject("close_expired");
  await turn();
  assert.equal(pending(), false);
  assert.equal(field(ui).value, "first\nrecovered 🧭  ");
  await shortcut();
  const save = command(ui, "save_note");
  save.resolve({ ...save.args, outcome: "busy" });
  await turn();
});

test("after bounded Busy retries a new edit can checkpoint with the same token", async t => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), "base");
  await ui.button("Edit Source").props.onClick();
  editInput(field(ui), "insertText", "draft", 5);
  await turn();
  for (const delay of [25, 75, 150]) {
    command(ui, "update_draft").reject("draft_busy");
    await turn();
    t.mock.timers.tick(delay);
    await turn();
  }
  command(ui, "update_draft").reject("draft_busy");
  await turn();
  assert.equal(ui.protectClose(), true);
  assert.equal(ui.calls.length, 0);
  editInput(field(ui), "insertText", "draft!", 6);
  await turn();
  const next = command(ui, "update_draft");
  assert.equal(next.args.token, "a0");
  assert.equal(next.args.source, "draft!");
  next.resolve("d1");
  await turn();
  assert.equal(ui.protectClose(), false);
});

async function editBase(ui, paths) {
  await reopen(ui, version("fresh", "a0"), "base", "fresh", paths);
  await ui.button("Edit Source").props.onClick();
  return field(ui);
}

function mountWithRetainedBridge(t) {
  const ui = mount();
  const { __TAURI_INTERNALS__ } = globalThis.window;
  let unmounted = false;
  t.after(() => {
    if (!unmounted) ui.unmount();
    delete globalThis.window;
  });
  return {
    ui,
    unmount() {
      unmounted = true;
      ui.unmount();
      // Late IPC must reach the mock even after the renderer has gone away.
      globalThis.window = { __TAURI_INTERNALS__ };
    },
  };
}

test("unmount retires a checkpoint queued in the current turn", async t => {
  const { ui, unmount } = mountWithRetainedBridge(t);
  const editor = await editBase(ui);
  editInput(editor, "insertText", "draft", 5);
  assert.equal(ui.calls.length, 0);
  unmount();
  await turn();
  assert.equal(ui.calls.length, 0);
});

for (const action of ["Save", "Discard changes"]) {
  test(`unmount blocks queued checkpoint and waiting ${action} after a late acknowledgement`, async t => {
    const { ui, unmount } = mountWithRetainedBridge(t);
    const editor = await editBase(ui);
    editInput(editor, "insertText", "draft", 5);
    await turn();
    const write = command(ui, "update_draft");
    editInput(editor, "insertText", "draft!", 6);
    const waiting = ui.button(action).props.onClick();
    assert.equal(ui.calls.length, 0);
    unmount();
    write.resolve("d1");
    await turn();
    assert.equal(ui.calls.length, 0);
    await waiting;
  });
}

for (const offeredDraft of [false, true]) {
  test(`unmount stops Busy backoff for ${offeredDraft ? "recovery deletion" : "checkpoint writes"}`, async t => {
    t.mock.timers.enable({ apis: ["setTimeout"] });
    const { ui, unmount } = mountWithRetainedBridge(t);
    if (offeredDraft) {
      await reopen(ui, version("fresh", "d4", offered()));
      ui.button("Discard saved draft").props.onClick();
    } else {
      const editor = await editBase(ui);
      editInput(editor, "insertText", "draft", 5);
    }
    await turn();
    command(ui, "update_draft").reject("draft_busy");
    await turn();
    assert.equal(ui.calls.length, 0);
    unmount();
    t.mock.timers.tick(250);
    await turn();
    assert.equal(ui.calls.length, 0);
  });
}

test("Notebook invalidation keeps the undone draft copyable and revokes close authorization", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const editor = await editBase(ui, ["A.md", "B.md"]);
  editInput(editor, "insertText", "draft A", 7);
  await turn();
  command(ui, "update_draft").resolve("d1");
  await turn();
  assert.equal(ui.protectClose(), false);

  // A separate replacement makes Undo restore the exact acknowledged text.
  editInput(editor, "insertFromPaste", "draft B", 7);
  await turn();
  const pending = command(ui, "update_draft");
  assert.equal(pending.args.source, "draft B");
  ui.button("Undo").props.onClick();
  await nextTick();
  assert.equal(editor.value, "draft A");
  const opening = ui.button("B.md").props.onClick();
  command(ui, "read_note").reject("notebook_changed");
  await opening;
  pending.resolve("d2");
  await turn();
  assert.equal(field(ui).value, "draft A");
  assert.ok(ui.nodes().some(node => node.text === "Notebook unavailable. You can copy your draft."));
  assert.equal(ui.protectClose(), true);
  await ui.requestClose();
  assert.equal(ui.calls.length, 0);

  ui.button("Discard changes").props.onClick();
  await turn();
  assert.equal(field(ui), undefined);
  assert.equal(ui.calls.length, 0);
});

test("closing a split preserves checkpoint ownership in the background tab", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await reopen(ui, version("fresh", "a0"), "base", "fresh", ["A.md", "B.md"]);
  const opening = (await splitChoice(ui, "A.md", "B.md")).props.onClick();
  command(ui, "read_note").resolve({ session: "2", path: "B.md", revision: "beside",
    content: "B base", recovery: version("beside", "a0") });
  await opening;
  const beside = ui.nodes().find(node => node.props.class === "beside-note");
  await ui.nodes().find(node => node.tag === "button" && node.text === "Edit Source"
    && beside.contains(node)).props.onClick();
  const editor = ui.nodes().find(node => node.props.id === "beside-source-draft");
  editInput(editor, "insertText", "B draft", 7);
  await turn();
  const first = command(ui, "update_draft");
  editInput(editor, "insertText", "B draft!", 8);
  await ui.button("Close split").props.onClick();
  assert.equal(field(ui), undefined);
  first.resolve("d1");
  await turn();
  const second = command(ui, "update_draft");
  const pin = { session: "2", path: "B.md", revision: "beside", token: "d1", source: "B draft!" };
  assert.deepEqual(second.args, pin);
  second.resolve("d2");
  await turn();
  const closing = ui.requestClose();
  const validation = command(ui, "close_with_drafts");
  assert.deepEqual(validation.args.checkpoints, [{ ...pin, token: "d2" }]);
  validation.resolve();
  await closing;
});

for (const late of ["Save", "Save reread", "offered recovery reread"]) {
  test(`late ${late} cannot continue after unmount`, async t => {
    const { ui, unmount } = mountWithRetainedBridge(t);
    await reopen(ui, version("fresh", "d4", offered()));
    const latest = { session: "2", path: "A.md", revision: "after", content: source,
      recovery: version("after", "d4", offered(false)) };
    let pending;
    let complete;
    let recoveredSourceReads = 0;
    if (late === "offered recovery reread") {
      pending = ui.button("Recover draft").props.onClick();
      const read = command(ui, "read_note");
      const draft = {
        ...offered(),
        // Observe use of the draft body, beyond the note identity and recovery metadata.
        get source() {
          recoveredSourceReads++;
          return source;
        },
      };
      complete = () => read.resolve({ ...latest, content: original, recovery: version("after", "d4", draft) });
    } else {
      await recover(ui, version("verified", "d4", offered()));
      pending = ui.button("Save").props.onClick();
      const save = command(ui, "save_note");
      complete = () => save.resolve({ ...save.args, outcome: "committed" });
      if (late === "Save reread") {
        complete();
        await turn();
        const read = command(ui, "read_note");
        complete = () => read.resolve(latest);
      }
    }
    unmount();
    complete();
    await turn();
    assert.equal(ui.calls.length, 0);
    await pending;
    assert.equal(recoveredSourceReads, 0, "read the source of a retired recovery reply");
  });
}
