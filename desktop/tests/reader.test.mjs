import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import test from "node:test";
import { appendTransaction, applyCommand, markdownCommands, replay, transaction } from "../src/markdown-edit.ts";
import { editableSource, exactSource } from "../src/source-edit.ts";
import { createRenderer, markRaw, nextTick } from "vue";
import { compileScript, parse } from "vue/compiler-sfc";
import { notebookFolders, pathGroups, previewMarkdown, splitLiteral } from "../src/reader.ts";

function editState(text, start = 0, end = start, direction = "backward") {
  return { text, selection: { start, end, direction, scroll: 23 } };
}

test("Markdown commands preserve exact unaffected source and map selections", () => {
  const original = "\uFEFFfirst 🧭\r\n\tlast line  ";
  const format = editableSource(original);
  const before = editState(format.text, 0, 8);
  const bold = applyCommand("bold", before);
  assert.equal(exactSource(format, bold.text), "\uFEFF**first 🧭**\r\n\tlast line  ");
  assert.deepEqual(bold.selection, { start: 2, end: 10, direction: "backward", scroll: 23 });
  for (const { id } of markdownCommands) {
    for (const [start, end, direction] of [[0, 0, "none"], [0, 8, "forward"], [0, 9, "backward"], [20, 20, "none"]]) {
      const state = editState(format.text, start, end, direction);
      const after = applyCommand(id, state);
      const edit = transaction(state, after);
      assert.ok(edit, `command ${id} changes [${start}, ${end}]`);
      assert.deepEqual(replay(after.text, edit, false), state);
      assert.deepEqual(replay(state.text, edit, true), after);
    }
  }
  const invalid = editState("🧭", 1);
  for (const { id } of markdownCommands) assert.equal(applyCommand(id, invalid), invalid);

  const listText = "  - [X] 觀測  \n\n\t2) e\u0301 👩‍🔬\nuntouched";
  const lists = editState(listText, 0, listText.indexOf("untouched"));
  assert.equal(applyCommand("checklist", lists).text, "  - [X] 觀測  \n\n\t- [ ] e\u0301 👩‍🔬\nuntouched");
  assert.equal(applyCommand("numbered", lists).text, "  1. 觀測  \n\n\t2. e\u0301 👩‍🔬\nuntouched");
  assert.equal(applyCommand("bullet", lists).text, "  - 觀測  \n\n\t- e\u0301 👩‍🔬\nuntouched");
  assert.equal(applyCommand(2, editState("## A\u2028B\u2029C  ")).text, "A\u2028B\u2029C  ");
  assert.equal(applyCommand(6, editState("## Title")).text, "###### Title");
  assert.deepEqual(applyCommand("link", editState("Atlas", 0, 5)), editState("[Atlas]()", 8, 8, "none"));
  assert.deepEqual(applyCommand("link", editState("", 0)), editState("[]()", 1, 1, "none"));
  const fencedLine = applyCommand("code", editState("a\nb", 1, 2));
  assert.equal(fencedLine.text, "```\na\n```\nb");
  assert.equal(fencedLine.text.slice(fencedLine.selection.start, fencedLine.selection.end), "\n");
  const code = "  ```` inside  ";
  assert.equal(applyCommand("code", editState(code, 3)).text, "`````\n" + code + "\n`````");
});

test("history deltas retain whole Unicode scalars and stay bounded", () => {
  const from = editState("x😀end", 1, 3);
  const to = editState("x😁end", 3);
  const edit = transaction(from, to);
  assert.equal(edit.removed, "😀");
  assert.equal(edit.inserted, "😁");
  assert.equal(transaction(from, from), null);
  let stack = [];
  for (let i = 0; i < 110; i++) stack = appendTransaction(stack, edit);
  assert.equal(stack.length, 100);
  const large = editState("x".repeat(2 * 1024 * 1024 + 1));
  const selection = editState(large.text.slice(1), 0, large.text.length - 1);
  for (const [before, after] of [
    [selection, applyCommand("bold", selection)],
    [from, large],
    [large, from],
  ]) {
    const newest = transaction(before, after);
    assert.deepEqual(appendTransaction(stack, newest), [newest]);
    assert.deepEqual(replay(after.text, newest, false), before);
    assert.deepEqual(replay(before.text, newest, true), after);
  }
});

test("literal emphasis compares lowercase scalars and keeps non-overlapping original slices", () => {
  assert.deepEqual(splitLiteral("🧭 É.K  é.k ÉxK", " é.k "), ["🧭", " É.K ", "", " é.k ", "ÉxK"]);
  assert.deepEqual(splitLiteral("🧭k Aaa", "K"), ["🧭", "k", " Aaa"]);
  assert.deepEqual(splitLiteral("Aaa", "aa"), ["", "Aa", "a"]);
  assert.deepEqual(splitLiteral("ß", "ss"), ["ß"]);
  assert.deepEqual(splitLiteral("İ", "i\u0307"), ["İ"]);
  assert.deepEqual(splitLiteral("E\u0301", "é"), ["E\u0301"]);
});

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
const markdownEditUrl = new URL("../src/markdown-edit.ts", import.meta.url).href;
const draftEditorUrl = componentUrl("DraftEditor", {
  "./NoteReader.vue": noteReaderUrl,
  "./markdown-edit": markdownEditUrl,
});
const { default: App } = await import(componentUrl("App", {
  "./reader": readerUrl,
  "./source-edit": sourceEditUrl,
  "./notebook": new URL("../src/notebook.ts", import.meta.url).href,
  "./NoteReader.vue": noteReaderUrl,
  "./DraftEditor.vue": draftEditorUrl,
}));

const renderedText = node => node.text + node.children.map(renderedText).join("");

const macKeys = { metaKey: true, ctrlKey: false };
const linuxKeys = { metaKey: false, ctrlKey: true };

function mount(platform = "MacIntel", nativeHistoryMenu = false) {
  Object.defineProperty(globalThis.navigator, "platform", { configurable: true, value: platform });
  const root = { children: [] };
  const calls = [];
  const menuStates = [];
  let deliverMenu;
  const listeners = new Map();
  const document = { documentElement: {}, get activeElement() { return focused; } };
  let viewport = 1040;
  let focused;
  function* descendants(node) {
    for (const child of node.children) {
      yield child;
      yield* descendants(child);
    }
  }
  function node(tag, text = "") {
    let captured;
    return markRaw({
      tag, text, children: [], props: {},
      ownerDocument: document,
      get clientWidth() { return viewport; },
      setPointerCapture(id) { captured = id; },
      hasPointerCapture(id) { return captured === id; },
      releasePointerCapture() { captured = undefined; },
      focus() {
        const previous = focused;
        if (previous !== this) previous?.props.onBlur?.();
        focused = this;
        if (previous !== this) this.props.onFocus?.();
        let stopped = false;
        const event = { target: this, stopPropagation() { stopped = true; } };
        for (let target = this; target && !stopped; target = target.parent) {
          if (typeof target.props?.onFocusin === "function") target.props.onFocusin(event);
        }
      },
      setSelectionRange(start, end, direction) {
        this.selectionStart = start;
        this.selectionEnd = end;
        this.selectionDirection = direction;
      },
      scrollIntoView(options) { this.revealOptions = options; },
      querySelectorAll(selector) {
        assert.equal(selector, ".open-note > button:first-child");
        return [...descendants(this)].filter(child => child.tag === "button"
          && child.props["aria-label"]?.startsWith("Switch to "));
      },
      querySelector(selector) {
        return [...descendants(this)].find(child => {
          if (selector === "[data-source-line]") return "data-source-line" in child.props;
          if (selector === '[aria-current="true"]') return child.props["aria-current"] === "true";
          return child.tag === selector;
        });
      },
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
    patchProp(target, key, previous, value) {
      target.props[key] = value;
      if (target.tag === "textarea" && key === "value") target.value = value;
    },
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
  function dispatch(type, event = {}) {
    listeners.get(type)?.callback(event);
    return nextTick();
  }
  globalThis.window = {
    addEventListener(type, callback, capture) { listeners.set(type, { callback, capture }); },
    removeEventListener(type, callback, capture) {
      assert.deepEqual(listeners.get(type), { callback, capture });
      listeners.delete(type);
    },
    matchMedia(query) {
      assert.equal(query, "(max-width: 36rem)");
      return { matches: viewport <= 576 };
    },
    getComputedStyle(element) {
      assert.equal(element, document.documentElement);
      return { fontSize: "16px" };
    },
    __TAURI_INTERNALS__: {
      transformCallback: nativeHistoryMenu ? callback => {
        deliverMenu = callback;
        return 1;
      } : undefined,
      invoke(command, args) {
        if (nativeHistoryMenu && command === "plugin:event|listen") {
          assert.equal(args.event, "markdown-history-menu");
          assert.deepEqual(args.target, { kind: "WebviewWindow", label: "main" });
          return Promise.resolve(1);
        }
        if (nativeHistoryMenu && command === "plugin:event|unlisten") return Promise.resolve();
        if (nativeHistoryMenu && command === "set_markdown_history_menu") {
          menuStates.push(args);
          return Promise.resolve();
        }
        return new Promise((resolve, reject) => calls.push({ command, args, resolve, reject }));
      },
    },
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener() {} },
  };
  const app = createApp(App);
  app.mount(root);
  const nodes = () => [...descendants(root)];
  return {
    calls, nodes, dispatch, listeners,
    menuStates,
    menuAction(generation, redo = false) { deliverMenu({ payload: { generation, redo } }); },
    resize(width) { viewport = width; return dispatch("resize"); },
    submitSearch(phrase) {
      if (phrase !== undefined) {
        nodes().find(node => node.tag === "input").props.onInput({ target: { value: phrase } });
      }
      return nodes().find(node => node.tag === "form").props.onSubmit({ preventDefault() {} });
    },
    protectClose() { return app._instance.exposed.protectClose(); },
    get focused() { return focused; },
    button(label) {
      const button = nodes().find(n => n.tag === "button" && (n.props["aria-label"] ?? n.text) === label);
      assert.ok(button, `missing button: ${label}`);
      return button;
    },
    unmount() {
      app.unmount();
      delete globalThis.window;
      assert.equal(listeners.size, 0);
    },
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

const hit = (path, line, excerpt = "Friday <script>") => ({ path, line, excerpt });
const searchReply = (call, hits, flags = {}) => ({
  session: call.args.session, generation: call.args.order, hits,
  incomplete: false, truncated: false, ...flags,
});
const sourceReply = (call, row, content, revision = null) => ({
  ...call.args, path: row.path, line: row.line, content, revision, sameBase: false,
});
const sourceLabel = row => `Show source: ${row.path}, line ${row.line}`;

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

test("search form, exact source focus and scroll, and Back preserve results and bytes", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const row = hit("Nested/種.md", 203);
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
  assert.ok(ui.nodes().some(node => node.text === row.excerpt));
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
  assert.ok(ui.nodes().every(node => node.tag !== "mark"));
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
  assert.deepEqual(marks(), []);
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

test("Notebook separator handles bounded pointer and keyboard resize and the stacked breakpoint", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", ["A/Note.md"]));
  await picking;
  await ui.button("Browse folders").props.onClick();
  await ui.button("Open folder A/").props.onClick();
  const location = ui.focused;
  assert.equal(renderedText(location), "A/");
  const layout = () => ui.nodes().find(node => node.props.class === "notebook");
  const divider = () => ui.nodes().find(node => node.props.role === "separator");
  const values = () => ["min", "now", "max"].map(key => divider().props["aria-value" + key]);
  const pointer = (handler, clientX, pointerId = 1) => divider().props[handler]({
    currentTarget: divider(), pointerId, clientX, button: 0, isPrimary: true,
  });
  async function key(key) {
    let prevented = false;
    divider().props.onKeydown({ key, preventDefault() { prevented = true; } });
    await nextTick();
    assert.equal(prevented, true);
  }

  assert.deepEqual(values(), [176, 281, 720]);
  assert.equal(layout().props.style, undefined);
  assert.equal(divider().props["aria-orientation"], "vertical");
  assert.equal(divider().props["aria-controls"], ui.nodes().find(node => node.tag === "nav").props.id);
  assert.ok(divider().props["aria-label"]);
  assert.equal(divider().props.tabindex, "0");

  pointer("onPointerdown", 283);
  assert.equal(divider().hasPointerCapture(1), true);
  pointer("onPointermove", 400, 2);
  await nextTick();
  assert.equal(values()[1], 281);
  pointer("onPointermove", 383);
  await nextTick();
  assert.equal(layout().props.style["--sidebar-width"], "381px");
  pointer("onPointermove", 2000);
  pointer("onPointercancel", 2000);
  pointer("onPointermove", 0);
  await nextTick();
  assert.deepEqual(values(), [176, 720, 720]);
  assert.equal(divider().hasPointerCapture(1), false);

  pointer("onPointerdown", 720);
  pointer("onPointermove", -100);
  divider().releasePointerCapture(1);
  pointer("onLostpointercapture", -100);
  pointer("onPointermove", 700);
  await nextTick();
  assert.equal(values()[1], 176);
  pointer("onPointerdown", 176);
  pointer("onPointerup", 176);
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
  assert.equal(handle.hasPointerCapture(1), false);
  await ui.resize(820);
  assert.deepEqual(values(), [176, 192, 500]);
  assert.equal(renderedText(location), "A/");
  assert.ok(ui.nodes().includes(location));
  assert.equal(ui.calls.length, 0);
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

function editorKey(field, key, code, options = {}) {
  let prevented = false;
  field.parent.parent.parent.props.onKeydown({
    key, code, target: field, ...macKeys, shiftKey: false,
    preventDefault() { prevented = true; }, ...options,
  });
  return prevented;
}

function historyInput(field, inputType, options = {}) {
  const event = {
    target: field, inputType, isTrusted: true, cancelable: true, defaultPrevented: false,
    preventDefault() { this.defaultPrevented = true; },
    ...options,
  };
  field.props.onBeforeinput(event);
  return event;
}

function editInput(field, inputType, value, caret, options = {}) {
  const event = { target: field, inputType, ...options };
  field.props.onBeforeinput(event);
  field.value = value;
  field.setSelectionRange(caret, caret, "none");
  field.props.onInput(event);
}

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
  await ui.button("Switch to " + right).props.onClick();
  assert.ok(ui.nodes().some(node => node.text === "Saved."));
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
  async function load(label, path, revision) {
    const opening = ui.button(label).props.onClick();
    const read = ui.calls.shift();
    assert.equal(read.command, "read_note");
    assert.equal(read.args.path, path);
    read.resolve({ session: "1", path, revision, content: disk.get(path) });
    await opening;
  }

  await load(b, b, "b-old");
  await load(a, a, "a");
  await load("Open beside " + b, b, "b");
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
  await ui.button("Open beside " + b).props.onClick();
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

  const split = ui.button("Open beside " + b).props.onClick();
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

test("backlinks are scoped to a displayed note and stale replies cannot cross tabs", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const path = "F/Target.md";
  const source = "Source.md";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [path, source]));
  await picking;

  async function open(label, target) {
    const opening = ui.button(label).props.onClick();
    const read = ui.calls.shift();
    assert.equal(read.args.path, target);
    read.resolve({ session: "1", path: target, revision: null, content: "read-only fixture" });
    await opening;
  }
  await open(path, path);
  assert.ok(ui.nodes().some(node => node.text.includes("safe editing snapshot is unavailable")));
  const pending = ui.button("Find backlinks").props.onClick();
  const lookup = ui.calls.shift();
  assert.deepEqual(lookup.args, { session: "1", path });
  await open(source, source);
  lookup.resolve({ session: "1", path, hits: [{ path: source, line: 3 }], truncated: false });
  await pending;
  assert.ok(!ui.nodes().some(node => renderedText(node) === "Source.md · line 3"));
  const tab = ui.button("Switch to " + path);
  tab.focus();
  await open("Switch to " + path, path);
  assert.ok(ui.focused === tab, "selecting a reading tab keeps focus on the tab");
  const repeat = ui.button("Find backlinks").props.onClick();
  ui.calls.shift().resolve({ session: "1", path, hits: [{ path: source, line: 3 }], truncated: false });
  await repeat;
  await open("Open backlink source Source.md, line 3", source);
  assert.equal(ui.button("Switch to " + source).props["aria-current"], "true");
});

test("opening a backlink to the beside pane focuses its draft without rereading", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  const target = "Target.md";
  const source = "Source.md";
  const picking = ui.button("Open Notebook").props.onClick();
  ui.calls.shift().resolve(selection("1", [target, source]));
  await picking;

  for (const [label, path] of [[source, source], [target, target], ["Open beside " + source, source]]) {
    const opening = ui.button(label).props.onClick();
    const read = ui.calls.shift();
    assert.equal(read.args.path, path);
    read.resolve({ session: "1", path, revision: path === source ? "source-rev" : null, content: "# Original" });
    await opening;
  }
  const lookup = ui.button("Find backlinks").props.onClick();
  ui.calls.shift().resolve({ session: "1", path: target, hits: [{ path: source, line: 3 }], truncated: false });
  await lookup;
  await ui.button("Edit Source").props.onClick();
  const field = ui.nodes().find(node => node.props.id === "beside-source-draft");
  const draft = "# Unsaved source";
  field.props.onInput({ target: { value: draft } });
  field.setSelectionRange(2, 5, "backward");
  field.scrollTop = 18;
  await nextTick();

  const row = ui.button("Open backlink source Source.md, line 3");
  row.focus();
  await row.props.onClick();
  assert.equal(ui.calls.length, 0);
  assert.ok(ui.focused === field);
  assert.equal(field.props.value, draft);
  assert.deepEqual([field.selectionStart, field.selectionEnd, field.selectionDirection, field.scrollTop],
    [2, 5, "backward", 18]);
  assert.equal(ui.button("Close tab " + source).props.disabled, true);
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


test("a backlink response from before editing cannot replace a later lookup on the same note", async t => {
  const ui = mount();
  t.after(() => ui.unmount());
  await editableNote(ui, "original");
  await ui.button("Cancel").props.onClick();
  const old = ui.button("Find backlinks").props.onClick();
  const oldLookup = ui.calls.shift();
  await ui.button("Edit Source").props.onClick();
  await ui.button("Cancel").props.onClick();
  const fresh = ui.button("Find backlinks").props.onClick();
  const freshLookup = ui.calls.shift();
  oldLookup.resolve({ session: "1", path: "A.md", hits: [], truncated: false });
  await old;
  assert.equal(ui.button("Find backlinks").props.disabled, true);
  assert.ok(ui.nodes().some(node => node.text === "Finding backlinks…"));
  freshLookup.resolve({ session: "1", path: "A.md", hits: [{ path: "B.md", line: 1 }], truncated: false });
  await fresh;
  assert.ok(ui.button("Open backlink source B.md, line 1"));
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
