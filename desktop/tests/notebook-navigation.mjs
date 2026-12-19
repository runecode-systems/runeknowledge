import assert from "node:assert/strict";
import test from "node:test";
import { nextTick } from "vue";
import { renderedText, mount, selection } from "./renderer-harness.mjs";

test("opening, cancelled replacement, failed replacement and partial inspection", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "A /種  .md";
  const open = ui.button("Open Notebook");
  assert.equal(ui.focused, open);

  const opening = open.props.onClick();
  await nextTick();
  assert.equal(open.props["aria-disabled"], true);
  assert.match(open.props.class, /\bis-pending\b/);
  await open.props.onClick();
  assert.equal(ui.calls.length, 1);
  ui.calls.shift().resolve(selection("1", [path], 2));
  await opening;
  const note = ui.button(path);
  assert.equal(ui.focused, note);
  assert.equal(ui.calls.length, 0);
  assert.ok(ui.nodes().some(n => n.props.role === "status" && n.tag === "p" && n.children.some(child => child.text.includes("2"))));

  const read = note.props.onClick();
  const readCall = ui.calls.shift();
  assert.equal(readCall.command, "read_note");
  assert.deepEqual(readCall.args, { session: "1", path, order: 1 });
  const payload = "\uFEFF# Hello\r\n\r\n![remote](https://example.test/image) [link](javascript:alert(1))\n"
    + "```\n\t<img src=x>\r\n```";
  readCall.resolve({ session: "1", path, content: payload });
  await read;
  const reader = ui.nodes().find(n => n.tag === "section");
  assert.equal(ui.focused, note);
  assert.equal(note.props["aria-current"], "true");
  assert.ok(ui.nodes().some(n => n.props.role === "heading" && renderedText(n) === "Hello"));
  assert.ok(ui.nodes().some(n => n.tag === "code" && renderedText(n) === "\t<img src=x>\r\n"));
  assert.ok(ui.nodes().some(n => n.tag === "p" && renderedText(n).includes("![remote]")));
  assert.ok(ui.nodes().every(n => !["img", "a", "script"].includes(n.tag)
    && !["src", "href", "innerHTML"].some(prop => prop in n.props)));

  const source = ui.button("Source");
  source.focus();
  await source.props.onClick({ currentTarget: source });
  assert.equal(ui.focused, source);
  assert.equal(source.props["aria-pressed"], true);
  assert.equal(renderedText(ui.nodes().find(n => n.tag === "pre")), payload);
  assert.equal(ui.calls.length, 0);

  reader.scrollTop = 75;
  const reopen = ui.button("Open Notebook");
  const cancel = reopen.props.onClick();
  await nextTick();
  assert.equal(ui.nodes().find(n => n.tag === "pre").text, payload);
  ui.calls.shift().resolve(null);
  await cancel;
  assert.equal(ui.focused, reopen);
  assert.doesNotMatch(reopen.props.class, /\bis-pending\b/);
  assert.equal(source.props["aria-pressed"], true);
  assert.equal(ui.nodes().find(n => n.tag === "pre").text, payload);
  assert.equal(reader.scrollTop, 75);

  const failed = reopen.props.onClick();
  ui.calls.shift().reject("cannot_open");
  await failed;
  assert.ok(ui.nodes().some(n => n.text === "Could not open this Notebook"));
  assert.ok(!ui.nodes().includes(reader));
  assert.equal(ui.focused, ui.button("Open Notebook"));
});

test("browse, Up and reveal preserve the exact selection, view and scroll without native calls", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "Projects/Atlas/種 %20  .md";
  const paths = ["Root.md", path, "Projects /Atlas/種 %20  .md", "Projects/Other.md"];
  const click = label => ui.button(label).props.onClick();
  const notePaths = () => ui.nodes().filter(n => n.tag === "button" && paths.includes(n.props["aria-label"]))
    .map(n => n.props["aria-label"]);
  const opening = click("Open Notebook");
  ui.calls.shift().resolve(selection("1", paths, 1));
  await opening;
  assert.deepEqual(notePaths(), paths);
  assert.equal(ui.focused, ui.button(paths[0]));

  await click("Browse folders");
  assert.equal(ui.focused.props.tabindex, "-1");
  assert.ok(ui.nodes().some(n => n.text === "Notebook root"));
  assert.ok(!ui.nodes().some(n => n.props["aria-label"] === "Up to parent folder"));
  assert.deepEqual(notePaths(), [paths[0]]);
  assert.ok(ui.button("Open folder Projects /"));
  await click("Open folder Projects/");
  assert.deepEqual(notePaths(), [paths[3]]);
  await click("Open folder Projects/Atlas/");
  assert.equal(ui.focused.children[0].text, "Projects/Atlas/");
  assert.deepEqual(notePaths(), [path]);
  assert.equal(ui.calls.length, 0);
  assert.ok(ui.nodes().some(n => n.text === "Partial inspection."));

  const reading = click(path);
  const read = ui.calls.shift();
  assert.equal(read.command, "read_note");
  assert.deepEqual(read.args, { session: "1", path, order: 1 });
  read.resolve({ session: "1", path, content: "# Seed log\n", revision: null });
  await reading;
  const source = ui.button("Source");
  await source.props.onClick({ currentTarget: source });
  const pane = ui.nodes().find(n => n.tag === "section");
  pane.scrollTop = 88;
  await click("Up to parent folder");
  assert.equal(ui.focused.children[0].text, "Projects/");
  assert.deepEqual(notePaths(), [paths[3]]);
  await click("Show containing folder");
  assert.equal(ui.focused.children[0].text, "Projects/Atlas/");
  assert.equal(ui.button(path).props["aria-current"], "true");

  const cancelled = click("Open Notebook");
  await nextTick();
  assert.equal(ui.button("All notes").props["aria-disabled"], true);
  await click("All notes");
  ui.calls.shift().resolve(null);
  await cancelled;
  assert.deepEqual(notePaths(), [path]);
  assert.equal(ui.focused, ui.button("Open Notebook"));
  await click("All notes");
  assert.equal(ui.focused.children[0].text, "All notes");
  assert.deepEqual(notePaths(), paths);
  assert.equal(ui.button(path).props["aria-current"], "true");
  assert.equal(source.props["aria-pressed"], true);
  assert.equal(pane.scrollTop, 88);
  assert.equal(ui.nodes().find(n => n.tag === "pre").text, "# Seed log\n");
  assert.equal(ui.calls.length, 0);

  await click("Show containing folder");
  const stale = click(path);
  const oldRead = ui.calls.shift();
  const replacement = click("Open Notebook");
  ui.calls.shift().resolve(selection("2", [path]));
  await replacement;
  oldRead.reject("notebook_changed");
  await stale;
  assert.ok(ui.button("Browse folders"));
  assert.equal(ui.focused, ui.button(path));
  await click("Browse folders");
  await click("Open folder Projects/");
  await click("Open folder Projects/Atlas/");
  const revoked = click(path);
  ui.calls.shift().reject("inactive_session");
  await revoked;
  assert.equal(ui.focused, ui.button("Open Notebook"));
  assert.ok(!ui.nodes().some(n => n.tag === "nav"));

  const reopened = click("Open Notebook");
  ui.calls.shift().resolve(selection("3", [path]));
  await reopened;
  await click("Browse folders");
  const failed = click("Open Notebook");
  ui.calls.shift().reject("cannot_open");
  await failed;
  assert.equal(ui.focused, ui.button("Open Notebook"));
  assert.ok(!ui.nodes().some(n => n.tag === "nav"));
});

test("revealing the containing folder uses the note selected in the same tick", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const first = "A/First.md";
  const second = "B/Second.md";
  const opening = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [first, second]));
  await opening;
  const readingFirst = ui.button(first).props.onClick();
  ui.calls.shift().resolve({ session: "1", path: first, content: "# First" });
  await readingFirst;

  const reveal = ui.button("Show containing folder").props.onClick;
  const readingSecond = ui.button(second).props.onClick();
  const revealing = reveal();
  ui.calls.shift().resolve({ session: "1", path: second, content: "# Second" });
  await Promise.all([readingSecond, revealing]);

  const location = ui.nodes().find(n => n.props.class === "sidebar-location path-label");
  assert.equal(renderedText(location), "B/");
  assert.equal(ui.focused, location);
  assert.equal(ui.button(second).props["aria-current"], "true");
  assert.equal(ui.calls.length, 0);
});

for (const [firstAction, expectedLocation] of [
  ["Up to parent folder", "Notebook root"],
  ["Open folder A/B/C/", "A/B/"],
  ["Show containing folder", "X/"],
]) {
  test(`${firstAction} then Up in the same tick uses the live folder`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const click = label => ui.button(label).props.onClick();
    const path = "X/Y/Note.md";
    const opening = click("Open Notebook");
    ui.calls.shift().resolve(selection("1", ["A/B/C/Note.md", path]));
    await opening;
    const reading = click(path);
    ui.calls.shift().resolve({ session: "1", path, content: "# Note" });
    await reading;
    await click("Browse folders");
    await click("Open folder A/");
    await click("Open folder A/B/");

    const up = ui.button("Up to parent folder").props.onClick;
    await Promise.all([click(firstAction), up()]);

    const location = ui.nodes().find(n => n.props.class === "sidebar-location path-label");
    assert.equal(renderedText(location), expectedLocation);
    assert.equal(ui.focused, location);
    assert.equal(ui.calls.length, 0);
  });
}

for (const [label, oldPath] of [
  ["Open folder Old/", "Old/Note.md"],
  ["Show containing folder", "Secret/Old.md"],
]) {
  test(`retired ${label} leaves the replacement Notebook in All notes`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const click = label => ui.button(label).props.onClick();
    const location = () => ui.nodes().find(n => n.props.class === "sidebar-location path-label");
    const opening = click("Open Notebook");
    ui.calls.shift().resolve(selection("1", [oldPath]));
    await opening;

    if (label === "Show containing folder") {
      const reading = click(oldPath);
      ui.calls.shift().resolve({ session: "1", path: oldPath, content: "# Old note" });
      await reading;
    } else {
      await click("Browse folders");
    }
    const retired = ui.button(label).props.onClick;

    // Leave a valid folder action waiting for its focus update when the picker starts.
    const priorFocus = ui.focused;
    const navigating = retired();
    const replacing = click("Open Notebook");
    await navigating;
    assert.equal(ui.focused, priorFocus);

    ui.calls.shift().resolve(selection("2", ["New.md", oldPath]));
    await replacing;
    const firstNote = ui.button("New.md");
    assert.equal(ui.focused, firstNote);

    await retired();
    await nextTick();
    assert.equal(renderedText(location()), "All notes");
    assert.equal(ui.focused, firstNote);
    assert.ok(ui.button(oldPath));
    assert.equal(ui.calls.length, 0);
  });
}

test("view switching preserves pane position and reveals the activated control", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "Long fictional breadcrumb/".repeat(30) + "Long fictional title.md";
  const opening = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [path]));
  await opening;
  const reading = ui.button(path).props.onClick();
  ui.calls.shift().resolve({ session: "1", path, content: "# Lantern survey\n\nEntry\n".repeat(300) });
  await reading;

  const pane = ui.nodes().find(n => n.tag === "section");
  for (const label of ["Source", "Read"]) {
    const control = ui.button(label);
    pane.scrollTop = 600;
    control.focus();
    await control.props.onClick({ currentTarget: control });
    assert.equal(pane.scrollTop, 600);
    assert.equal(ui.focused, control);
    assert.equal(control.props["aria-pressed"], true);
    assert.deepEqual(control.revealOptions, { block: "nearest", inline: "nearest" });
  }
});

test("empty and partial-empty selections, stale and mismatched reads, retry and revocation", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  async function openNotebook(value) {
    const opening = ui.button("Open Notebook").props.onClick();
    ui.calls.shift().resolve(value);
    await opening;
  }
  await openNotebook(selection("1"));
  assert.ok(ui.nodes().some(n => n.text === "No Markdown notes found"));
  await openNotebook(selection("2", [], 1));
  assert.ok(ui.nodes().some(n => n.text === "No readable notes found"));
  await ui.button("Browse folders").props.onClick();
  assert.equal(ui.focused.children[0].text, "Notebook root");
  assert.ok(ui.nodes().every(n => n.tag !== "ul"));
  assert.ok(ui.nodes().some(n => n.text === "Partial inspection."));
  assert.equal(ui.calls.length, 0);
  await openNotebook(selection("3", ["Composed/é.md", "Decomposed/e\u0301.md"]));
  const slowRead = ui.button("Composed/é.md").props.onClick();
  const slow = ui.calls.shift();
  const chosen = ui.button("Decomposed/e\u0301.md");
  const fastRead = chosen.props.onClick();
  ui.calls.shift().resolve({ session: "3", path: "Decomposed/é.md", content: "mismatched" });
  await fastRead;
  slow.resolve({ ...slow.args, content: "stale" });
  await slowRead;
  assert.equal(chosen.props["aria-current"], "true");
  assert.ok(ui.nodes().some(n => n.props.role === "alert"));
  assert.ok(ui.nodes().every(n => !/mismatched|stale/.test(n.text)));

  await ui.button("Browse folders").props.onClick();
  await ui.button("Open folder Composed/").props.onClick();
  const retrying = ui.button("Retry note").props.onClick();
  const retry = ui.calls.shift();
  assert.deepEqual(retry.args, { session: "3", path: "Decomposed/e\u0301.md", order: 3 });
  retry.resolve({ ...retry.args, content: "" });
  await retrying;
  assert.ok(ui.nodes().some(n => n.text === "This note is empty."));
  assert.ok(ui.button("Source"));
  assert.ok(ui.button("Composed/é.md"));
  assert.ok(ui.nodes().some(n => n.text === "Composed/"));

  await ui.button("All notes").props.onClick();
  const oldSession = chosen.props.onClick();
  const oldCall = ui.calls.shift();
  await openNotebook(selection("4", ["Decomposed/e\u0301.md"]));
  oldCall.resolve({ ...oldCall.args, content: "from an earlier session" });
  await oldSession;
  const replacement = ui.button("Decomposed/e\u0301.md");
  assert.equal(replacement.props["aria-current"], undefined);
  assert.ok(ui.nodes().every(n => !n.text.includes("from an earlier session")));

  const revoked = replacement.props.onClick();
  ui.calls.shift().reject("notebook_changed");
  await revoked;
  assert.ok(ui.nodes().some(n => n.text === "Notebook unavailable"));
  assert.equal(ui.focused, ui.button("Open Notebook"));
});

test("Notebook separator handles bounded pointer and keyboard resize and the stacked breakpoint", async t => {
  const ui = mount();
  let mounted = true;
  t.after(() => { if (mounted) ui.unmount(); });
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", ["A/Note.md"]));
  await picking;
  await ui.button("Browse folders").props.onClick();
  await ui.button("Open folder A/").props.onClick();
  const location = ui.focused;
  assert.equal(renderedText(location), "A/");
  const layout = () => ui.nodes().find(node => node.props.class?.split(" ").includes("notebook"));
  const divider = () => ui.nodes().find(node => node.props.role === "separator");
  const values = () => ["min", "now", "max"].map(key => divider().props["aria-value" + key]);
  const dragging = () => layout().props.class.includes("sidebar-dragging");
  const pointer = (handler, clientX, pointerId = 1, button = 0) => {
    let prevented = false;
    divider().props[handler]({
      currentTarget: divider(), pointerId, clientX, button, isPrimary: true,
      preventDefault() { prevented = true; },
    });
    return prevented;
  };
  async function key(key) {
    let prevented = false;
    divider().props.onKeydown({ key, preventDefault() { prevented = true; } });
    await nextTick();
    assert.equal(prevented, true);
  }

  assert.deepEqual(values(), [176, 281, 720]);
  assert.equal(layout().props.style, undefined);
  assert.equal(divider().props["aria-orientation"], "vertical");
  const navigation = ui.nodes().find(node => node.tag === "nav");
  assert.equal(divider().props["aria-controls"], navigation.props.id);
  assert.equal(navigation.parent, layout());
  assert.equal(divider().parent, layout());
  assert.ok(divider().props["aria-label"]);
  assert.equal(divider().props.tabindex, "0");

  assert.equal(dragging(), false);
  assert.equal(pointer("onPointerdown", 283, 1, 2), false);
  assert.equal(pointer("onPointerdown", 283), true);
  assert.equal(divider().hasPointerCapture(1), true);
  pointer("onPointermove", 400, 2);
  pointer("onPointercancel", 400, 2);
  await nextTick();
  assert.equal(dragging(), true);
  assert.equal(values()[1], 281);
  pointer("onPointermove", 383);
  await nextTick();
  assert.equal(layout().props.style["--sidebar-width"], "381px");
  pointer("onPointermove", 2000);
  pointer("onPointercancel", 2000);
  pointer("onPointermove", 0);
  await nextTick();
  assert.deepEqual(values(), [176, 720, 720]);
  assert.equal(dragging(), false);
  assert.equal(divider().hasPointerCapture(1), false);

  pointer("onPointerdown", 720);
  pointer("onPointermove", -100);
  divider().releasePointerCapture(1);
  pointer("onLostpointercapture", -100);
  pointer("onPointermove", 700);
  await nextTick();
  assert.equal(values()[1], 176);
  assert.equal(dragging(), false);
  pointer("onPointerdown", 176);
  pointer("onPointerup", 176);
  await nextTick();
  assert.equal(dragging(), false);
  assert.equal(divider().hasPointerCapture(1), false);

  divider().focus();
  await key("ArrowRight");
  assert.equal(values()[1], 192);
  assert.ok(ui.nodes().find(node => node.tag === "main").props.class.includes("keyboard-focus"));
  await key("ArrowLeft");
  assert.equal(values()[1], 176);
  await key("End");
  assert.equal(values()[1], 720);
  await ui.resize(800);
  assert.deepEqual(values(), [176, 480, 480]);
  await key("Home");
  assert.equal(values()[1], 176);
  await key("ArrowRight");
  pointer("onPointerdown", 192);
  const handle = divider();
  await ui.resize(576);
  assert.equal(divider(), undefined);
  assert.equal(dragging(), false);
  assert.equal(handle.hasPointerCapture(1), false);
  await ui.resize(820);
  assert.deepEqual(values(), [176, 192, 500]);
  assert.equal(renderedText(location), "A/");
  assert.ok(ui.nodes().includes(location));
  assert.equal(ui.calls.length, 0);

  pointer("onPointerdown", 192);
  await nextTick();
  assert.equal(dragging(), true);
  await ui.resize(840);
  assert.equal(dragging(), false);
  assert.equal(divider().hasPointerCapture(1), false);

  pointer("onPointerdown", 192);
  const replacedHandle = divider();
  const replacing = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("2", ["New.md"]));
  await replacing;
  assert.notEqual(divider(), replacedHandle);
  assert.equal(dragging(), false);
  assert.equal(replacedHandle.hasPointerCapture(1), false);

  pointer("onPointerdown", 192);
  const unmountedHandle = divider();
  ui.unmount();
  mounted = false;
  assert.equal(unmountedHandle.hasPointerCapture(1), false);
});
