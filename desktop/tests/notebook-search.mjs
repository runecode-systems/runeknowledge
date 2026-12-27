import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { nextTick } from "vue";
import { renderedText, mount, selection, splitChoice } from "./renderer-harness.mjs";

const hit = (path, line, excerpt = "Friday <script>") => ({ kind: "body", path, line, excerpt });
const searchReply = (call, hits, flags = {}) => ({
  session: call.args.session, generation: call.args.order, hits,
  incomplete: false, truncated: false, ...flags,
});
const sourceReply = (call, row, content, revision = null) => ({
  ...call.args, path: row.path, line: row.line ?? null, content, revision, sameBase: false,
});
const sourceLabel = row => `Show source: ${row.path}, line ${row.line}`;

test("one Notebook search sits above both panes and tabs have only switch and close actions", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const [primary, beside] = ["A.md", "B.md"];
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("scope", [primary, beside]));
  await picking;
  const searchInputs = () => ui.nodes().filter(node => node.tag === "input" && node.props.type === "search");
  const [input] = searchInputs();
  const form = input.parent;
  const column = form.parent;
  assert.equal(column.props.class, "reading-column");
  input.props.onInput({ target: { value: "Friday" } });

  for (const path of [beside, primary]) {
    const reading = ui.button(path).props.onClick();
    ui.calls.shift().resolve({ session: "scope", path, content: "# Friday" });
    await reading;
  }
  for (const path of [beside, primary]) {
    const tab = ui.button("Switch to " + path).parent;
    assert.deepEqual(tab.children.filter(node => node.tag === "button"),
      [ui.button("Switch to " + path), ui.button("Close tab " + path)]);
  }
  const splitting = (await splitChoice(ui, primary, beside)).props.onClick();
  ui.calls.shift().resolve({ session: "scope", path: beside, content: "# Friday" });
  await splitting;
  const panes = column.children.find(node => node.props.class === "note-split");
  assert.ok(panes);
  assert.deepEqual(panes.children.filter(node => node.tag !== "#comment").map(node => node.props.class),
    ["active-note", "beside-note"]);
  assert.ok(column.children.indexOf(form) < column.children.indexOf(panes));
  assert.deepEqual(searchInputs(), [input]);
  assert.equal(input.props.value, "Friday");

  const searching = ui.submitSearch();
  const call = ui.calls.shift();
  assert.equal(call.command, "search_notebook");
  assert.equal(call.args.session, "scope");
  assert.equal(call.args.phrase, "Friday");
  const row = hit(beside, 1);
  call.resolve(searchReply(call, [row]));
  await searching;
  assert.ok(ui.button(sourceLabel(row)));
  await ui.button("Close split").props.onClick();
  assert.deepEqual(searchInputs(), [input]);
  assert.equal(input.props.value, "Friday");
  assert.ok(ui.button(sourceLabel(row)));
});

test("a retained containing-folder action leaves search focus in place in the same tick", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "A/Note.md";
  const opening = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [path]));
  await opening;
  const reading = ui.button(path).props.onClick();
  ui.calls.shift().resolve({ session: "1", path, content: "# Note" });
  await reading;

  const reveal = ui.button("Show containing folder").props.onClick;
  const input = ui.nodes().find(n => n.tag === "input" && n.props.id === "notebook-search");
  input.focus();
  const searching = ui.submitSearch("Friday");
  const revealing = reveal();
  const search = ui.calls.shift();
  assert.equal(search.command, "search_notebook");
  search.resolve(searchReply(search, [hit(path, 1)]));
  await Promise.all([searching, revealing]);

  assert.equal(ui.focused, input);
  const location = ui.nodes().find(n => n.props.class === "sidebar-location path-label");
  assert.equal(renderedText(location), "All notes");
  assert.ok(ui.button(sourceLabel(hit(path, 1))));
  assert.equal(ui.calls.length, 0);
});

for (const recoveryError of [null, "notebook_changed", "inactive_session"]) {
  test(`Show source revokes cached results on ${recoveryError ?? "invalidated save"}`, async t => {
    const ui = mount();
    t.after(() => ui.unmount());
    const row = hit("A.md", 1, "revoked excerpt");
    const picking = ui.button("Open Notebook").props.onClick();
    ui.calls.shift().resolve(selection("1", [row.path, "B.md"]));
    await picking;

    const lateSearch = ui.submitSearch("older phrase");
    const oldSearch = ui.calls.shift();
    const searching = ui.submitSearch("current phrase");
    const search = ui.calls.shift();
    search.resolve(searchReply(search, [row]));
    await searching;

    const show = ui.button(sourceLabel(row));
    const lateSource = show.props.onClick();
    const oldSource = ui.calls.shift();
    const opening = show.props.onClick();
    const open = ui.calls.shift();
    open.resolve(sourceReply(open, row, "cached original", "editable"));
    await opening;
    await ui.button("Show containing folder").props.onClick();
    assert.equal(renderedText(ui.focused), "Notebook root");
    await ui.button("Edit Source").props.onClick();
    const editing = ui.nodes().find(node => node.tag === "textarea");
    editing.props.onInput({ target: { value: "keep this draft" } });
    const back = ui.button("Back to results");
    assert.equal(back.props.disabled, true);
    const reveal = ui.button("Show containing folder");
    assert.equal(reveal.props.disabled, true);
    await reveal.props.onClick();

    const saving = ui.button("Save").props.onClick();
    const save = ui.calls.shift();
    save.resolve({ ...save.args, outcome: recoveryError ? "stale" : "invalidated" });
    await saving;
    if (recoveryError) {
      const reread = ui.button("Reread original note");
      const comparing = reread.props.onClick();
      ui.calls.shift().resolve({ session: "1", path: row.path, content: "cached external" });
      await comparing;
      assert.ok(ui.nodes().some(node => node.text === "cached external"));
      const failing = reread.props.onClick();
      ui.calls.shift().reject(recoveryError);
      await failing;
    }

    assert.ok(!ui.nodes().includes(back));
    assert.equal(ui.nodes().find(node => node.tag === "input").props.value, "");
    assert.equal(editing.props.value, "keep this draft");
    assert.equal(editing.props.readonly, false);
    assert.equal(ui.focused, editing);
    assert.equal(ui.button("Open Notebook").props.disabled, true);
    assert.equal(ui.button("B.md").props.disabled, true);
    assert.ok(!ui.nodes().includes(reveal));
    const allNotes = ui.button("All notes");
    assert.equal(allNotes.props.disabled, true);
    await allNotes.props.onClick();
    assert.equal(ui.focused, editing);
    assert.equal(ui.button("Save").props.disabled, true);
    assert.equal(ui.protectClose(), true);
    await nextTick();
    assert.ok(ui.nodes().some(node => node.text.includes("copy your draft")));
    assert.ok(ui.nodes().every(node => node.tag !== "pre"));

    oldSearch.resolve(searchReply(oldSearch, [row]));
    oldSource.resolve(sourceReply(oldSource, row, "late original"));
    await Promise.all([lateSearch, lateSource]);
    await back.props.onClick();
    assert.ok(ui.nodes().includes(editing));
    assert.ok(ui.nodes().every(node => node.text !== row.excerpt && node.tag !== "pre"));

    ui.button("Discard changes").props.onClick();
    await nextTick();
    assert.equal(ui.protectClose(), false);
    assert.equal(ui.focused, ui.button("Open Notebook"));
    assert.ok(ui.nodes().some(node => node.text === "Notebook unavailable"));
    await back.props.onClick();
    assert.ok(ui.nodes().every(node => !["pre", "nav", "textarea", "input"].includes(node.tag)
      && node.text !== row.excerpt && node.text !== "Back to results"));
    assert.equal(ui.calls.length, 0);
  });
}

test("search status announces the accepted phrase and shown result count", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "A.md";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("scope", [path]));
  await picking;

  const input = ui.nodes().find(node => node.props.id === "notebook-search");
  input.focus();
  const superseded = ui.submitSearch("older phrase");
  const older = ui.calls.shift();
  const phrase = "Friday <script>";
  const searching = ui.submitSearch(phrase);
  const current = ui.calls.shift();
  await nextTick();
  const heading = ui.nodes().find(node => node.tag === "h2" && node.text === "Search results");
  const statuses = () => heading.parent.children.filter(node => node.props.role === "status");
  const [status] = statuses();
  assert.equal(renderedText(status), "Searching this Notebook…");
  assert.equal(current.args.phrase, phrase);

  const rows = Array.from({ length: 50 }, (_, index) => hit(path, index + 1, phrase));
  current.resolve(searchReply(current, rows, { incomplete: true, truncated: true }));
  await searching;
  const announcement = `50 results shown for “${phrase}”.`;
  assert.equal(statuses()[0], status);
  assert.equal(renderedText(status), announcement);
  assert.ok(ui.nodes().every(node => node.tag !== "script"));
  assert.equal(ui.focused, input);

  input.props.onInput({ target: { value: "unsubmitted edit" } });
  await nextTick();
  assert.equal(input.props.value, "unsubmitted edit");
  assert.equal(renderedText(status), announcement);
  older.resolve(searchReply(older, [hit(path, 51, "older phrase")]));
  await superseded;
  assert.deepEqual(statuses().map(renderedText), [
    announcement,
    "Search incomplete. Some notes or matches could not be included.",
    "More matches exist. Search is limited to the first 50 matches.",
  ]);
  assert.equal(ui.focused, input);

  const single = ui.submitSearch("one phrase");
  const lookup = ui.calls.shift();
  lookup.resolve(searchReply(lookup, [hit(path, 1, "one phrase")]));
  await single;
  assert.deepEqual(statuses().map(renderedText), ["1 result shown for “one phrase”."]);
  assert.equal(ui.focused, input);
  assert.equal(ui.calls.length, 0);
});

test("search form, exact source focus and scroll, and Back preserve results and bytes", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const row = hit("Nested/種.md", 203, "A Friday <script>");
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("scope", [row.path]));
  await picking;
  assert.ok(ui.nodes().some(node => node.tag === "label" && node.text === "Search this Notebook"));
  const assertKeyboardFocus = expected => {
    for (const tag of ["header", "main"]) {
      const region = ui.nodes().find(node => node.tag === tag);
      assert.equal(!!region.props.class?.includes("keyboard-focus"), expected, tag);
    }
  };
  assert.equal(ui.listeners.get("pointerdown").capture, true);
  assert.equal(ui.listeners.get("keydown").capture, true);
  const input = ui.nodes().find(node => node.tag === "input");
  await ui.dispatch("pointerdown", { target: input });
  input.focus();
  assert.equal(ui.focused, input);
  assertKeyboardFocus(false);

  await ui.dispatch("keydown", { key: "Tab" });
  assertKeyboardFocus(true);
  await ui.dispatch("pointerdown", { target: input });
  assert.equal(ui.focused, input);
  assertKeyboardFocus(false);
  await ui.dispatch("keydown", { key: "F", target: input });
  input.props.onInput({ target: { value: "F" } });
  await nextTick();
  assert.equal(ui.focused, input);
  assertKeyboardFocus(false);
  await ui.dispatch("keydown", { key: "Tab", shiftKey: true });
  assertKeyboardFocus(true);

  // Form submission is the native Enter-key path.
  const searching = ui.submitSearch(" friday ");
  const search = ui.calls.shift();
  assert.equal(search.command, "search_notebook");
  assert.deepEqual(search.args, { session: "scope", order: search.args.order, phrase: " friday " });
  search.resolve(searchReply(search, [row]));
  await searching;
  const excerpt = ui.nodes().find(node => node.props.class === "search-excerpt");
  assert.equal(renderedText(excerpt), row.excerpt);
  assert.deepEqual(ui.nodes().filter(node => node.tag === "mark").map(renderedText), [" Friday "]);
  assert.ok(ui.nodes().every(node => node.tag !== "script"));
  const reader = ui.nodes().find(node => node.tag === "section");
  reader.scrollTop = 83;
  ui.nodes().find(node => node.tag === "input").props.onInput({ target: { value: "unsent" } });
  const show = ui.button(sourceLabel(row));
  show.focus();
  await ui.dispatch("keydown", { key: "Enter" });
  const opening = show.props.onClick();
  const open = ui.calls.shift();
  assert.equal(open.command, "show_source");
  assert.deepEqual(open.args, { session: "scope", generation: search.args.order, ordinal: 0, order: 1 });
  const before = "\uFEFFheading\r\n" + "Earlier\n".repeat(201);
  const line = "Standalone\r Friday  Friday friday, unsent";
  const content = before + line;
  open.resolve(sourceReply(open, row, content));
  await opening;
  assert.equal(ui.button("Source").props["aria-pressed"], true);
  const target = ui.focused;
  assert.equal(renderedText(target), line);
  assert.equal(target.props.tabindex, "-1");
  assert.equal(target.props["aria-label"], `Line 203: ${line}`);
  assert.deepEqual(target.revealOptions, { block: "center" });
  assertKeyboardFocus(true);
  assert.deepEqual(ui.nodes().filter(node => node.tag === "mark").map(renderedText), [" Friday ", " Friday "]);
  const pre = ui.nodes().find(node => node.tag === "pre");
  assert.equal(renderedText(pre), content);

  reader.scrollTop = 1700;
  ui.nodes().find(node => node.tag === "input").props.onInput({ target: { value: "unsent" } });
  await ui.button("Back to results").props.onClick();
  assert.equal(ui.nodes().find(node => node.tag === "input").props.value, " friday ");
  assert.equal(ui.focused, ui.button(sourceLabel(row)));
  assert.equal(ui.focused.props["aria-current"], "true");
  assertKeyboardFocus(true);
  assert.deepEqual(ui.nodes().filter(node => node.tag === "mark").map(renderedText), [" Friday "]);
  assert.equal(reader.scrollTop, 83);
  assert.equal(ui.calls.length, 0);
});

test("cross-folder search, verified source and Back preserve sidebar navigation", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "Projects/Atlas/種.md";
  const content = readFileSync(new URL("../../examples/" + path, import.meta.url), "utf8");
  const rows = [
    hit("Projects/Atlas/Meeting notes.md", 7, "Mira will label both trays on Friday."),
    hit(path, 3, content.split("\n")[2]),
  ];
  const click = label => ui.button(label).props.onClick({ currentTarget: ui.button(label) });
  const location = () => ui.nodes().find(node => node.props.class === "sidebar-location path-label");
  const pane = () => ui.nodes().find(node => node.tag === "section");
  const marks = () => ui.nodes().filter(node => node.tag === "mark").map(renderedText);
  const picking = click("Open Notebook");
  ui.calls.shift().resolve(selection("scope", ["A/Local.md", ...rows.map(row => row.path)]));
  await picking;
  assert.equal(ui.focused, ui.button("A/Local.md"));
  await click("Browse folders");
  await click("Open folder A/");
  assert.equal(ui.focused, location());
  assert.equal(renderedText(location()), "A/");

  const searching = ui.submitSearch("friday");
  const search = ui.calls.shift();
  assert.equal(search.command, "search_notebook");
  assert.equal(search.args.phrase, "friday");
  search.resolve(searchReply(search, rows));
  await searching;
  assert.deepEqual(marks(), ["Friday", "Friday"]);
  pane().scrollTop = 83;
  ui.nodes().find(node => node.tag === "input").props.onInput({ target: { value: "unsent" } });
  const opening = click(sourceLabel(rows[1]));
  const source = ui.calls.shift();
  assert.equal(source.command, "show_source");
  assert.equal(source.args.ordinal, 1);
  assert.equal(source.args.generation, search.args.order);
  source.resolve(sourceReply(source, rows[1], content));
  await opening;
  assert.equal(renderedText(ui.focused), rows[1].excerpt);
  assert.equal(renderedText(location()), "A/");
  assert.deepEqual(marks(), ["Friday"]);
  await click("Read");
  assert.deepEqual(marks(), ["Friday"]);
  await click("Source");

  pane().scrollTop = 170;
  await click("Show containing folder");
  assert.equal(renderedText(location()), "Projects/Atlas/");
  assert.equal(ui.button(path).props["aria-current"], "true");
  await click("Up to parent folder");
  assert.equal(renderedText(location()), "Projects/");
  assert.equal(pane().scrollTop, 170);
  assert.deepEqual(marks(), ["Friday"]);
  assert.equal(ui.calls.length, 0);

  const cancelling = click("Open Notebook");
  const picker = ui.calls.shift();
  assert.equal(picker.command, "choose_notebook");
  picker.resolve(null);
  await cancelling;
  assert.equal(renderedText(location()), "Projects/");
  assert.equal(pane().scrollTop, 170);
  assert.deepEqual(marks(), ["Friday"]);

  await click("Back to results");
  assert.equal(renderedText(location()), "Projects/");
  assert.equal(ui.nodes().find(node => node.tag === "input").props.value, "friday");
  assert.ok(ui.button(sourceLabel(rows[0])));
  assert.equal(ui.focused, ui.button(sourceLabel(rows[1])));
  assert.equal(ui.focused.props["aria-current"], "true");
  assert.equal(pane().scrollTop, 83);
  assert.deepEqual(marks(), ["Friday", "Friday"]);
  await click("All notes");
  const reading = click(path);
  const read = ui.calls.shift();
  assert.equal(read.command, "read_note");
  read.resolve({ ...read.args, content, revision: null });
  await reading;
  assert.deepEqual(marks(), []);
  assert.ok(ui.nodes().every(node => node.text !== "Back to results"));
  assert.equal(ui.calls.length, 0);
});

test("search decoration caps repeated matches and preserves literal Markdown", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const row = hit("A.md", 2);
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("scope", [row.path]));
  await picking;

  const searching = ui.submitSearch("x");
  const search = ui.calls.shift();
  search.resolve(searchReply(search, [row]));
  await searching;
  const opening = ui.button(sourceLabel(row)).props.onClick();
  const open = ui.calls.shift();
  const line = "x".repeat(100_000) + "\rX😀x";
  const content = "\uFEFF  ```\r\n" + line;
  open.resolve(sourceReply(open, row, content));
  await opening;

  function assertCappedText(label) {
    const pre = ui.nodes().find(node => node.props["aria-label"] === label);
    assert.ok(pre);
    assert.equal(ui.nodes().filter(node => node.tag === "mark").length, 256);
    assert.equal(renderedText(pre), content);
  }
  assertCappedText("Markdown source");
  const read = ui.button("Read");
  await read.props.onClick({ currentTarget: read });
  assertCappedText("Literal Markdown preview");
});

test("stale results offer explicit refresh and expired search and source replies are ignored", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const row = hit("A.md", 2);
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("old", ["A.md", "B.md"]));
  await picking;

  const older = ui.submitSearch("older");
  const oldSearch = ui.calls.shift();
  const current = ui.submitSearch("Friday");
  const newSearch = ui.calls.shift();
  newSearch.resolve(searchReply(newSearch, [row]));
  await current;
  oldSearch.resolve(searchReply(oldSearch, [hit("B.md", 1)]));
  await older;
  assert.ok(ui.button(sourceLabel(row)));

  const denied = ui.button(sourceLabel(row)).props.onClick();
  ui.calls.shift().reject("source_changed");
  await denied;
  assert.ok(ui.nodes().some(node => node.props.role === "alert" && node.text.includes("source changed")));
  assert.ok(!ui.nodes().some(node => node.tag === "pre"));

  const refresh = ui.button("Search again").props.onClick();
  const refreshed = ui.calls.shift();
  assert.equal(refreshed.args.phrase, "Friday");
  refreshed.resolve(searchReply(refreshed, [row]));
  await refresh;
  const pending = ui.button(sourceLabel(row)).props.onClick();
  const oldSource = ui.calls.shift();
  const read = ui.button("B.md").props.onClick();
  const note = ui.calls.shift();
  note.resolve({ session: "old", path: "B.md", content: "ordinary note Friday" });
  await read;
  oldSource.resolve(sourceReply(oldSource, row, "A\nFriday"));
  await pending;
  assert.ok(ui.nodes().some(node => node.tag === "p" && renderedText(node) === "ordinary note Friday"));
  assert.ok(ui.nodes().every(node => node.tag !== "mark" && !("data-source-line" in node.props)));

  const late = ui.submitSearch("old session");
  const lateSearch = ui.calls.shift();
  const replacement = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("new", ["A.md"]));
  await replacement;
  lateSearch.resolve(searchReply(lateSearch, [row]));
  await late;
  assert.equal(ui.nodes().find(node => node.tag === "input").props.value, "");
  assert.ok(ui.nodes().every(node => node.props["aria-label"] !== sourceLabel(row)));
});

test("search distinguishes incomplete and empty, and Back is blocked throughout a draft", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", ["A.md"]));
  await picking;
  for (const incomplete of [false, true]) {
    const searching = ui.submitSearch("Friday");
    const lookup = ui.calls.shift();
    lookup.resolve(searchReply(lookup, [], { incomplete, truncated: incomplete }));
    await searching;
    assert.ok(ui.nodes().some(node => node.text === (incomplete
      ? "No matches could be shown." : "No matches in this Notebook.")));
    assert.equal(ui.nodes().some(node => node.text.includes("Search incomplete.")), incomplete);
    assert.equal(ui.nodes().some(node => node.text.includes("More matches exist.")), incomplete);
  }
  const searching = ui.submitSearch("Friday");
  const lookup = ui.calls.shift();
  const row = hit("A.md", 2);
  lookup.resolve(searchReply(lookup, [row]));
  await searching;
  const opening = ui.button(sourceLabel(row)).props.onClick();
  const open = ui.calls.shift();
  open.resolve(sourceReply(open, row, "heading\r\nFriday\r\nlast", "editable"));
  await opening;
  assert.equal(renderedText(ui.focused), "Friday");
  assert.equal(renderedText(ui.nodes().find(node => node.tag === "pre")),
    "heading\r\nFriday\r\nlast");
  await ui.button("Edit Source").props.onClick();
  assert.equal(ui.button("Back to results").props.disabled, true);
  await ui.button("Back to results").props.onClick();
  await ui.submitSearch();
  assert.equal(ui.calls.length, 0);
  assert.ok(ui.nodes().some(node => node.tag === "textarea"));
  await ui.button("Cancel").props.onClick();
  assert.ok(ui.nodes().every(node => node.tag !== "mark" && !("data-source-line" in node.props)));
  await ui.button("Back to results").props.onClick();
  assert.equal(ui.focused, ui.button(sourceLabel(row)));
});

test("verified literal marks survive view toggles and preserve preview blocks and inert text", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const row = hit("A.md", 1);
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [row.path]));
  await picking;
  const phrase = "種🧭.[x]";
  const original = "種🧭.[X]";
  const marks = () => ui.nodes().filter(node => node.tag === "mark");
  const toggle = label => ui.button(label).props.onClick({ currentTarget: ui.button(label) });
  const cases = [
    [
      `# ${original}\n\nA <img src=x> ${original} and ${phrase}\n\n- ${original}\n\n4. ${original}\n\n> ${original}\n\n~~~\n${original}\n~~~`,
      ["div", "p", "p", "li", "li", "blockquote", "code"],
      [original, original, phrase, original, original, original, original],
    ],
    [`<script>${original}</script>\n# ${phrase}`, ["pre", "pre"], [original, phrase]],
  ];
  for (const [content, parents, expectedMarks] of cases) {
    const searching = ui.submitSearch(phrase);
    const lookup = ui.calls.shift();
    await nextTick();
    assert.equal(marks().length, 0);
    lookup.resolve(searchReply(lookup, [row]));
    await searching;
    const opening = ui.button(sourceLabel(row)).props.onClick();
    const source = ui.calls.shift();
    assert.equal(marks().length, 0);
    source.resolve(sourceReply(source, row, content));
    await opening;
    assert.deepEqual(marks().map(renderedText), [original]);
    assert.equal(renderedText(ui.nodes().find(node => node.tag === "pre")), content);
    await toggle("Read");
    assert.deepEqual(marks().map(mark => mark.parent.tag), parents);
    assert.deepEqual(marks().map(renderedText), expectedMarks);
    assert.ok(ui.nodes().every(node => node.tag !== "script" && node.tag !== "img"));
    if (parents[0] === "pre") assert.equal(renderedText(marks()[0].parent), content);
    await toggle("Source");
    assert.deepEqual(marks().map(renderedText), [original]);
    assert.equal(renderedText(ui.nodes().find(node => node.tag === "pre")), content);

    const selecting = ui.button(row.path).props.onClick();
    const read = ui.calls.shift();
    read.resolve({ session: "1", path: row.path, content });
    await selecting;
    assert.equal(marks().length, 0);
    await toggle("Read");
    assert.equal(marks().length, 0);
  }
});

test("body results highlight only the excerpt when the path also matches", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "Match/Match.md";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [path]));
  await picking;
  const searching = ui.submitSearch("match");
  const search = ui.calls.shift();
  search.resolve(searchReply(search, [hit(path, 1, "Match in body")]));
  await searching;
  const marks = ui.nodes().filter(node => node.tag === "mark");
  assert.deepEqual(marks.map(mark => [mark.parent.props.class, renderedText(mark)]), [
    ["search-excerpt", "Match"],
  ]);
  const row = ui.button(sourceLabel(hit(path, 1))).parent;
  assert.equal(renderedText(row.children[0].children.find(node => node.tag === "bdi")), path);
});

test("filename and folder rows verify exact notes without line markers and restore results", async t => {
  const ui = mount("Linux x86_64");
  t.after(() => ui.unmount());
  const path = "Match/e\u0301.md";
  const filename = "mATCH/Deep/<Match>.md";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [path, filename]));
  await picking;
  const searching = ui.submitSearch("match");
  const search = ui.calls.shift();
  const folder = { path, kind: "folder" };
  const file = { path: filename, kind: "filename" };
  search.resolve(searchReply(search, [folder, file]));
  await searching;
  assert.deepEqual(ui.nodes().filter(node => node.tag === "mark").map(renderedText), ["Match", "Match"]);
  assert.deepEqual(ui.nodes().filter(node => node.tag === "bdi" && node.parent.parent.tag === "li")
    .slice(-2).map(renderedText), [path, filename]);
  const button = row => ui.button(`Open note: ${row.path}`);
  for (const [row, badge] of [[folder, "Folder match"], [file, "Filename match"]]) {
    const action = button(row);
    const item = renderedText(action.parent);
    assert.ok(item.includes(badge));
    assert.ok(!item.includes("Line"));
    const reader = ui.nodes().find(node => node.props["aria-label"] === "Note contents");
    reader.scrollTop = 720;
    const opening = action.props.onClick();
    const read = ui.calls.shift();
    assert.equal(read.command, "show_source");
    assert.equal(read.args.session, "1");
    assert.equal(read.args.generation, search.args.order);
    assert.equal(read.args.ordinal, row === folder ? 0 : 1);
    const content = "# Verified Match";
    read.resolve(sourceReply(read, row, content, "editable"));
    await opening;
    assert.equal(ui.focused, reader);
    assert.equal(reader.scrollTop, 0);
    assert.ok(ui.nodes().some(node => node.props.role === "heading" && renderedText(node) === "Verified Match"));
    assert.ok(ui.nodes().every(node => node.tag !== "mark" && !("data-source-line" in node.props)));
    await ui.button("Back to results").props.onClick();
    assert.equal(ui.focused, button(row));
    assert.equal(reader.scrollTop, 720);
  }

  const stale = button(folder).props.onClick();
  ui.calls.shift().reject("source_changed");
  await stale;
  assert.ok(ui.nodes().some(node => node.props.role === "alert" && node.text.includes("source changed")));
  assert.ok(button(folder));
});
