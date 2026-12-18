import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import test from "node:test";
import { createRenderer, markRaw, nextTick } from "vue";
import { compileScript, parse } from "vue/compiler-sfc";
import { pathGroups, previewMarkdown } from "../src/reader.ts";

test("paths retain engine order, exact identities and consecutive parent runs", () => {
  const paths = ["A/0.md", "A/B/Same.md", "A/Same.md", "A /Same.md", "Same.md",
    "é/ note .md", "e\u0301/ note .md", "種/%20.md"];
  const groups = pathGroups(paths);
  assert.deepEqual(groups.map(group => group.parent), ["A", "A/B", "A", "A ", "", "é", "e\u0301", "種"]);
  assert.deepEqual(groups.flatMap(group => group.notes.map(entry => entry.path)), paths);
  assert.deepEqual(groups.slice(-3).map(group => group.notes[0].name), [" note .md", " note .md", "%20.md"]);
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

const readerUrl = new URL("../src/reader.ts", import.meta.url).href;
const noteReaderUrl = componentUrl("NoteReader", { "./reader": readerUrl });
const { default: App } = await import(componentUrl("App", {
  "./reader": readerUrl,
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
  assert.deepEqual(readCall.args, { session: "1", path });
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

  const retrying = ui.button("Retry note").props.onClick();
  const retry = ui.calls.shift();
  assert.deepEqual(retry.args, { session: "3", path: "Decomposed/e\u0301.md" });
  retry.resolve({ ...retry.args, content: "" });
  await retrying;
  assert.ok(ui.nodes().some(n => n.text === "This note is empty."));
  assert.ok(ui.button("Source"));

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
