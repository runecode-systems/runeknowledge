import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { appendTransaction, applyCommand, markdownCommands, replay, transaction } from "../src/markdown-edit.ts";
import { notebookFolders, pathGroups, previewMarkdown, splitLiteral } from "../src/reader.ts";
import { editableSource, exactSource } from "../src/source-edit.ts";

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
    colors.ink = luminance("#182525");
    const contrast = (a, b) => (Math.max(colors[a], colors[b]) + .05) / (Math.min(colors[a], colors[b]) + .05);
    assert.ok(contrast("primary-text", "primary-fill") >= 4.5, "welcome button text");
    assert.ok(contrast("ink", "surface-sketch") >= 4.5, "sketch ink on paper");
    for (const surface of ["surface-canvas", "surface-sidebar", "surface-inset", "surface-selected"]) {
      for (const [token, minimum] of [["text", 4.5], ["text-muted", 4.5], ["focus-ring", 3], ["selection-marker", 3], ["border", 3]]) {
        const ratio = contrast(token, surface);
        assert.ok(ratio >= minimum, `${token} on ${surface}: ${ratio}`);
      }
    }
  }
});

test("source conversion preserves formatting and rejects unsupported source", () => {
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

test("strong preview leaves ambiguous syntax literal and bounds strong nodes", () => {
  for (const text of [
    "***nested***", "**unclosed", "** two **", "**cross\nline**",
    "\\**escaped**", "`**code**`", "[**link**](https://example.invalid)",
    "**html** <img src=remote>", "![**embed**](remote)",
    "**first**".concat(" **again**".repeat(256)),
  ]) {
    assert.deepEqual(previewMarkdown(text), { kind: "blocks", blocks: [{ kind: "paragraph", text }] });
  }
});
