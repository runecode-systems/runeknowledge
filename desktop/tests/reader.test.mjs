import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import test from "node:test";
import { createRenderer, markRaw, nextTick } from "vue";
import { compileScript, parse } from "vue/compiler-sfc";
import { notebookFolders, pathGroups, previewMarkdown } from "../src/reader.ts";

test("paths retain engine order, exact identities and consecutive parent runs", () => {
  const paths = ["A/0.md", "A/B/Same.md", "A/Same.md", "A /Same.md", "Same.md",
    "é/ note .md", "e\u0301/ note .md", "種/%20.md"];
  const groups = pathGroups(paths);
  assert.deepEqual(groups.map(group => group.parent), ["A", "A/B", "A", "A ", "", "é", "e\u0301", "種"]);
  assert.deepEqual(groups.flatMap(group => group.notes.map(entry => entry.path)), paths);
  assert.deepEqual(groups.slice(-3).map(group => group.notes[0].name), [" note .md", " note .md", "%20.md"]);
});

test("folder projection keeps immediate children and exact direct notes in first-seen order", () => {
  const paths = ["A/Child/Deep/Same.md", "AB/Same.md", "A/First.md", "A /Same.md",
    "Same.md", "A/Same.md", "é/Same.md", "e\u0301/Same.md", "%20/Same.md", "a/Same.md"];
  const folders = notebookFolders(paths);
  assert.deepEqual(folders.get("").children.map(entry => entry.path), ["A", "AB", "A ", "é", "e\u0301", "%20", "a"]);
  assert.deepEqual(folders.get("").notes, [{ path: "Same.md", name: "Same.md" }]);
  assert.deepEqual(folders.get("A"), {
    parent: "", children: [{ path: "A/Child", name: "Child" }],
    notes: [{ path: "A/First.md", name: "First.md" }, { path: "A/Same.md", name: "Same.md" }],
  });
  assert.deepEqual(folders.get("A/Child"), {
    parent: "A", children: [{ path: "A/Child/Deep", name: "Deep" }], notes: [],
  });
  assert.deepEqual(folders.get("A/Child/Deep").notes.map(entry => entry.path), [paths[0]]);
  for (const folder of ["AB", "A ", "é", "e\u0301", "%20", "a"]) {
    assert.deepEqual(folders.get(folder).notes, [{ path: `${folder}/Same.md`, name: "Same.md" }]);
  }
  assert.deepEqual([...notebookFolders([])], [["", { parent: "", children: [], notes: [] }]]);
});

test("preview recognizes supported block boundaries and preserves fenced content", () => {
  const source = "\uFEFF---\r\nid: n42\r\n---\r\n## Heading ##\r\nFirst\r\nsecond\n"
    + "- One\n* Two\n4. Four\n5. Five\n> First\n>\n> Second\n~~~txt\r\n\t<code>\r\n~~\r\n~~~~\nAfter";
  assert.deepEqual(previewMarkdown(source), { kind: "blocks", blocks: [
    { kind: "paragraph", text: "---\r\nid: n42\r\n---" },
    { kind: "heading", level: 2, text: "Heading" },
    { kind: "paragraph", text: "First\r\nsecond" },
    { kind: "unordered", items: ["One", "Two"] },
    { kind: "ordered", start: 4, items: ["Four", "Five"] },
    { kind: "quote", text: "First\n\nSecond" },
    { kind: "code", text: "\t<code>\r\n~~\r\n" },
    { kind: "paragraph", text: "After" },
  ] });
});

test("headings preserve Unicode line and paragraph separators as content", () => {
  const lineTitle = "Line\u2028separator";
  const paragraphTitle = "Paragraph\u2029separator";
  const source = `Intro\r\n# ${lineTitle}\r##\t${paragraphTitle}\nAfter`;
  assert.deepEqual(previewMarkdown(source), { kind: "blocks", blocks: [
    { kind: "paragraph", text: "Intro" },
    { kind: "heading", level: 1, text: lineTitle },
    { kind: "heading", level: 2, text: paragraphTitle },
    { kind: "paragraph", text: "After" },
  ] });
});

test("heading suffix handling preserves attached hashes and bounds whitespace scanning", () => {
  const longTitle = "Prefix" + " \t".repeat(120_000) + "tail";
  const started = performance.now();
  const preview = previewMarkdown("# " + longTitle + "\n## Text \t### \t\n## Text## \t\n## ### \t");
  assert.ok(performance.now() - started < 1_000, "heading scan exceeded one second");
  assert.deepEqual(preview, { kind: "blocks", blocks: [
    { kind: "heading", level: 1, text: longTitle },
    { kind: "heading", level: 2, text: "Text" },
    { kind: "heading", level: 2, text: "Text## \t" },
    { kind: "heading", level: 2, text: "" },
  ] });
});

test("indented fences fall back to literal text before interpreting headings", () => {
  for (const marker of ["```", "~~~"]) {
    for (const indent of [" ", "  ", "   "]) {
      const source = "Paragraph\n" + indent + marker + "text\n# Inside";
      assert.deepEqual(previewMarkdown(source), { kind: "literal" });
      assert.deepEqual(previewMarkdown(source + "\n" + indent + marker + "\n# After"), { kind: "literal" });
    }
    assert.deepEqual(previewMarkdown(marker + "\n# Inside\n   " + marker + "\n# After"), {
      kind: "blocks", blocks: [
        { kind: "code", text: "# Inside\n" },
        { kind: "heading", level: 1, text: "After" },
      ],
    });
  }
});

test("empty, bounded and ambiguous input has an explicit result", () => {
  assert.equal(previewMarkdown("\uFEFF \t\r\n").kind, "empty");
  assert.equal(previewMarkdown("種".repeat(90_000)).kind, "limit");
  assert.equal(previewMarkdown("- item\n".repeat(4_001)).kind, "limit");
  assert.equal(previewMarkdown("# heading\n".repeat(2_001)).kind, "limit");
  for (const source of ["```\n# inside\n~~~", "---\n# inside", "- one\n  - two", "<script>\n# inside"]) {
    assert.equal(previewMarkdown(source).kind, "literal");
  }
});

test("disabled buttons use the disabled cursor and pending buttons use progress", () => {
  const css = readFileSync(new URL("../src/style.css", import.meta.url), "utf8");
  const cursorRules = [...css.matchAll(/([^{}]+)\{[^{}]*\bcursor:\s*(not-allowed|progress);[^{}]*\}/g)]
    .map(([, selector, cursor]) => [selector.trim(), cursor]);
  assert.deepEqual(cursorRules, [
    ['button:disabled, button[aria-disabled="true"]', "not-allowed"],
    ["button.is-pending", "progress"],
  ]);
});

test("both palettes meet contrast targets on their actual adjacent surfaces", () => {
  const css = readFileSync(new URL("../src/theme.css", import.meta.url), "utf8");
  const luminance = hex => {
    const channels = hex.match(/\w\w/g).map(pair => parseInt(pair, 16) / 255);
    const [r, g, b] = channels.map(value => value <= .04045
      ? value / 12.92 : ((value + .055) / 1.055) ** 2.4);
    return .2126 * r + .7152 * g + .0722 * b;
  };
  const themes = Array.from(css.matchAll(/:root \{([^}]+)\}/g));
  assert.equal(themes.length, 2);
  for (const [, theme] of themes) {
    const colors = Object.fromEntries([...theme.matchAll(/--([a-z-]+): (#\w{6});/g)]
      .map(([, token, hex]) => [token, luminance(hex)]));
    const contrast = (a, b) => (Math.max(colors[a], colors[b]) + .05) / (Math.min(colors[a], colors[b]) + .05);
    assert.ok(contrast("primary-text", "primary-fill") >= 4.5, "welcome button text");
    for (const surface of ["surface-canvas", "surface-sidebar", "surface-inset", "surface-selected"]) {
      for (const [token, minimum] of [["text", 4.5], ["text-muted", 4.5], ["focus-ring", 3], ["selection-marker", 3], ["border", 3]]) {
        const ratio = contrast(token, surface);
        assert.ok(ratio >= minimum, `${token} on ${surface}: ${ratio}`);
      }
    }
  }
});

// Compile the production components and exercise them using Vue's in-memory
// renderer. Only the native invoke boundary is mocked.
function componentUrl(name, imports) {
  const filename = `${name}.vue`;
  const source = readFileSync(new URL(`../src/${filename}`, import.meta.url), "utf8");
  const { descriptor, errors } = parse(source, { filename });
  assert.deepEqual(errors, []);
  const { content } = compileScript(descriptor, { id: name, inlineTemplate: true });
  const js = stripTypeScriptTypes(content).replace(/from (['"])([^'"]+)\1/g, (_, quote, specifier) =>
    `from ${JSON.stringify(imports[specifier] ?? import.meta.resolve(specifier))}`);
  return `data:text/javascript;base64,${Buffer.from(js).toString("base64")}`;
}

const sourceEditUrl = new URL("../src/source-edit.ts", import.meta.url).href;
const readerUrl = new URL("../src/reader.ts", import.meta.url).href;
const noteReaderUrl = componentUrl("NoteReader", { "./reader": readerUrl });
const { default: App } = await import(componentUrl("App", {
  "./reader": readerUrl,
  "./source-edit": sourceEditUrl,
  "./notebook": new URL("../src/notebook.ts", import.meta.url).href,
  "./NoteReader.vue": noteReaderUrl,
}));

function mount() {
  const root = { children: [] };
  const calls = [];
  let focused;
  function* descendants(node) {
    for (const child of node.children) {
      yield child;
      yield* descendants(child);
    }
  }
  function node(tag, text = "") {
    return markRaw({
      tag, text, children: [], props: {},
      focus() { focused = this; },
      scrollIntoView(options) { this.revealOptions = options; },
      querySelector(name) { return [...descendants(this)].find(child => child.tag === name); },
    });
  }
  function remove(child) {
    if (child.parent) child.parent.children.splice(child.parent.children.indexOf(child), 1);
    child.parent = null;
  }
  const { createApp } = createRenderer({
    createElement: nodeTag => node(nodeTag),
    createText: text => node("#text", text),
    createComment: () => node("#comment"),
    setText: (target, text) => { target.text = text; },
    setElementText: (target, text) => { target.text = text; target.children = []; },
    patchProp: (target, key, previous, value) => { target.props[key] = value; },
    parentNode: child => child.parent,
    nextSibling: child => child.parent?.children[child.parent.children.indexOf(child) + 1],
    insert(child, parent, anchor) {
      remove(child);
      const position = anchor ? parent.children.indexOf(anchor) : parent.children.length;
      parent.children.splice(position, 0, child);
      child.parent = parent;
    },
    remove,
  });
  globalThis.window = {
    __TAURI_INTERNALS__: {
      invoke(command, args) {
        return new Promise((resolve, reject) => calls.push({ command, args, resolve, reject }));
      },
    },
  };
  const app = createApp(App);
  app.mount(root);
  const nodes = () => [...descendants(root)];
  return {
    calls, nodes,
    protectClose() { return app._instance.exposed.protectClose(); },
    get focused() { return focused; },
    button(label) {
      const button = nodes().find(n => n.tag === "button" && (n.props["aria-label"] ?? n.text) === label);
      assert.ok(button, `missing button: ${label}`);
      return button;
    },
    unmount() { app.unmount(); delete globalThis.window; },
  };
}

const selection = (session, paths = [], diagnosticCount = 0) => ({
  session, paths, diagnosticCount, label: "Fictional Notebook",
});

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
  assert.ok(ui.nodes().some(n => n.props.role === "heading" && n.text === "Hello"));
  assert.ok(ui.nodes().some(n => n.tag === "code" && n.text === "\t<img src=x>\r\n"));
  assert.ok(ui.nodes().some(n => n.tag === "p" && n.text.includes("![remote]")));
  assert.ok(ui.nodes().every(n => !["img", "a", "script"].includes(n.tag)
    && !["src", "href", "innerHTML"].some(prop => prop in n.props)));

  const source = ui.button("Source");
  source.focus();
  await source.props.onClick({ currentTarget: source });
  assert.equal(ui.focused, source);
  assert.equal(source.props["aria-pressed"], true);
  assert.equal(ui.nodes().find(n => n.tag === "pre").text, payload);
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

test("source conversion preserves formatting and rejects unsupported source", async () => {
  const { editableSource, exactSource } = await import(sourceEditUrl);
  for (const source of ["", "plain", "\uFEFF", "\uFEFF---\r\n\t🧭 e\u0301  \r\nlast\u2028\u2029", "\n\tx  \n"]) {
    const format = editableSource(source);
    assert.equal(exactSource(format, format.text), source);
  }
  assert.equal(editableSource("first\r\nsecond\n"), null);
  assert.equal(editableSource("first\rsecond"), null);
  for (const input of ["\ud800", "\udc00", "\ud800x"]) {
    assert.equal(exactSource(editableSource(""), input), null);
  }
});

async function editableNote(ui, content, otherPath = "B.md", folder) {
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", ["A.md", otherPath]));
  await picking;
  const opening = ui.button("A.md").props.onClick();
  ui.calls.shift().resolve({ session: "1", path: "A.md", revision: "first", content });
  await opening;
  if (folder) {
    await ui.button("Browse folders").props.onClick();
    await ui.button(`Open folder ${folder}/`).props.onClick();
  }
  await ui.button("Edit Source").props.onClick();
  return ui.nodes().find(node => node.tag === "textarea");
}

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
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.protectClose(), true);

  editing.props.onCompositionend({ target: { value: "first\n🧭  " } });
  const pending = ui.button("Save").props.onClick();
  await ui.button("Save").props.onClick();
  await ui.button("Discard changes").props.onClick();
  await ui.button("Show containing folder").props.onClick();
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
  assert.ok(ui.nodes().some(node => node.text === "Copy any draft text you want to keep, then discard changes to switch notes."));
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

  const busyRead = ui.button("Reread original note").props.onClick();
  ui.calls.shift().reject("picker_busy");
  await busyRead;
  assert.equal(ui.button("Save").props.disabled, true);

  const reread = ui.button("Reread original note").props.onClick();
  const recovery = ui.calls.shift();
  lost.resolve({ ...lost.args, outcome: "committed" });
  await nextTick();
  assert.equal(ui.calls.length, 0);
  assert.equal(editing.props.value, "draft");
  recovery.resolve({ session: "1", path: "A.md", content: "original", sameBase: true, revision: "fresh" });
  await reread;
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
  assert.equal(hint.text, "Cancel editing to switch notes.");
  editing.props.onInput({ target: { value: "draft" } });
  await nextTick();
  assert.equal(hint.text, "Save or discard changes to switch notes.");
  const pending = saveButton.props.onClick();
  await nextTick();
  assert.match(saveButton.props.class, /\bis-pending\b/);
  const save = ui.calls.shift();
  save.resolve({ ...save.args, outcome: "stale" });
  await pending;
  assert.doesNotMatch(saveButton.props.class, /\bis-pending\b/);
  assert.equal(hint.text, "Copy any draft text you want to keep, then discard changes to switch notes.");
  const rereadButton = ui.button("Reread original note");
  const reread = rereadButton.props.onClick();
  await nextTick();
  assert.match(rereadButton.props.class, /\bis-pending\b/);
  ui.calls.shift().resolve({ session: "1", path: "A.md", content: "external", revision: "new" });
  await reread;
  assert.doesNotMatch(rereadButton.props.class, /\bis-pending\b/);
  assert.doesNotMatch(child.props.class ?? "", /\bis-pending\b/);
  assert.equal(child.props.disabled, true);
  assert.equal(child.props["aria-disabled"], true);
  await child.props.onClick();
  await ui.button("Show containing folder").props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.equal(ui.button("A.md").props["aria-current"], "true");
  assert.ok(ui.focused === editing, "blocked navigation leaves focus on the draft");
  assert.equal(ui.button("Save").props.disabled, true);
  assert.equal(editing.props.value, "draft");
  assert.ok(ui.nodes().some(node => node.tag === "pre" && node.text === "external"));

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
