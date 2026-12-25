import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { createRenderer, markRaw, nextTick } from "vue";
import { compileScript, parse } from "vue/compiler-sfc";

// Compile the production components and exercise them using Vue's in-memory
// renderer. Only the native invoke boundary is mocked.
const moduleUrls = new Map();
function rendererModule(specifier) {
  if (!specifier.startsWith("./")) return import.meta.resolve(specifier);
  const filename = specifier.slice(2) + (/\.(vue|ts)$/.test(specifier) ? "" : ".ts");
  const url = new URL(`../src/${filename}`, import.meta.url);
  if (moduleUrls.has(url.href)) return moduleUrls.get(url.href);
  let source = readFileSync(url, "utf8");
  if (filename.endsWith(".vue")) {
    const { descriptor, errors } = parse(source, { filename });
    assert.deepEqual(errors, []);
    source = compileScript(descriptor, { id: filename, inlineTemplate: true }).content;
  }
  const js = stripTypeScriptTypes(source).replace(/from (['"])([^'"]+)\1/g, (_, quote, dependency) =>
    `from ${JSON.stringify(rendererModule(dependency))}`);
  const moduleUrl = `data:text/javascript;base64,${Buffer.from(js).toString("base64")}`;
  moduleUrls.set(url.href, moduleUrl);
  return moduleUrl;
}

const { default: App } = await import(rendererModule("./App.vue"));

const renderedText = node => node.text + node.children.map(renderedText).join("");

const macKeys = { metaKey: true, ctrlKey: false };
const linuxKeys = { metaKey: false, ctrlKey: true };

function mount(platform = "MacIntel", nativeHistoryMenu = false, sketchGeometry) {
  const nativePen = !!sketchGeometry;
  Object.defineProperty(globalThis.navigator, "platform", { configurable: true, value: platform });
  const root = { children: [] };
  const calls = [];
  let captureProbes = false;
  const menuStates = [];
  let deliverMenu;
  const listeners = new Map();
  const frames = new Map();
  let nextFrame = 0;
  let selectedNode;
  const document = {
    createRange() {
      return { selectNodeContents(node) { this.node = node; } };
    },
    getSelection() {
      return {
        removeAllRanges() { selectedNode = undefined; },
        addRange(range) { selectedNode = range.node; },
      };
    },
    documentElement: {}, hasFocus: () => true, get activeElement() { return focused; },
    addEventListener(type, callback) { window.addEventListener(type, callback); },
    removeEventListener(type, callback) { window.removeEventListener(type, callback); },
    elementFromPoint() { return nodes().find(node => node.props["aria-label"] === "Ink drawing surface" && node.isConnected); },
  };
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
    const element = markRaw({
      tag, text, children: [], props: {}, style: {},
      ownerDocument: window.document,
      get previousElementSibling() {
        const siblings = this.parent?.children ?? [];
        return siblings.slice(0, Math.max(0, siblings.indexOf(this))).findLast(node => !node.tag.startsWith("#"));
      },
      get dataset() {
        return Object.fromEntries(Object.entries(this.props).filter(([key]) => key.startsWith("data-"))
          .map(([key, value]) => [key.slice(5).replace(/-([a-z])/g, (_, letter) => letter.toUpperCase()), String(value)]));
      },
      get clientWidth() { return viewport; },
      get isConnected() {
        for (let target = this; target; target = target.parent) if (target === root) return true;
        return false;
      },
      showModal() { this.open = true; },
      close() { this.open = false; },
      setPointerCapture(id) { captured = id; },
      hasPointerCapture(id) { return captured === id; },
      releasePointerCapture() { captured = undefined; },
      focus() {
        const previous = focused;
        if (previous !== this) {
          previous?.props.onBlur?.();
          for (let target = previous; target; target = target.parent) {
            target.props?.onFocusout?.({ target: previous, currentTarget: target, relatedTarget: this });
          }
          if (previous && nativePen) dispatch("focusout", { type: "focusout", relatedTarget: this });
        }
        focused = this;
        if (previous !== this) this.props.onFocus?.();
        let stopped = false;
        const event = { target: this, stopPropagation() { stopped = true; } };
        for (let target = this; target && !stopped; target = target.parent) {
          if (typeof target.props?.onFocusin === "function") target.props.onFocusin(event);
        }
        if (previous !== this && nativePen && !stopped) dispatch("focusin", { type: "focusin", target: this });
      },
      setSelectionRange(start, end, direction) {
        this.selectionStart = start;
        this.selectionEnd = end;
        this.selectionDirection = direction;
      },
      scrollIntoView(options) { this.revealOptions = options; },
      contains(target) { return this === target || [...descendants(this)].includes(target); },
      querySelectorAll(selector) {
        const data = /^\[(data-ink-(?:text|line))\]$/.exec(selector);
        if (data) return [...descendants(this)].filter(child => data[1] in child.props);
        assert.equal(selector, ".open-note > button:first-child");
        return [...descendants(this)].filter(child => child.tag === "button"
          && child.props["aria-label"]?.startsWith("Switch to "));
      },
      querySelector(selector) {
        return [...descendants(this)].find(child => {
          if (selector === "[data-source-line]") return "data-source-line" in child.props;
          if (selector === '[aria-current="true"]') return child.props["aria-current"] === "true";
          const end = /^\[data-ink-end="(\d+)"\]$/.exec(selector);
          if (end) return String(child.props["data-ink-end"]) === end[1];
          return child.tag === selector;
        });
      },
    });
    if (tag === "svg") sketchGeometry?.(element);
    return element;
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
    for (const { callback } of listeners.get(type) ?? []) callback(event);
    return nextTick();
  }
  globalThis.window = {
    document, innerWidth: 1040, innerHeight: 680, devicePixelRatio: 2,
    requestAnimationFrame(callback) { frames.set(++nextFrame, callback); return nextFrame; },
    cancelAnimationFrame(id) { frames.delete(id); },
    addEventListener(type, callback, capture) {
      const entries = listeners.get(type) ?? [];
      entries.push({ callback, capture });
      listeners.set(type, entries);
    },
    removeEventListener(type, callback, capture) {
      const entries = listeners.get(type);
      const index = entries?.findIndex(entry => entry.callback === callback && entry.capture === capture);
      assert.ok(index >= 0);
      entries.splice(index, 1);
      if (!entries.length) listeners.delete(type);
    },
    matchMedia(query) {
      assert.equal(query, "(max-width: 36rem)");
      return { matches: viewport <= 576 };
    },
    getComputedStyle(element) {
      if (nativePen && element !== document.documentElement) {
        return { visibility: "visible", opacity: "1", overflowX: "visible", overflowY: "visible" };
      }
      assert.equal(element, document.documentElement);
      return { fontSize: "16px" };
    },
    __TAURI_INTERNALS__: {
      transformCallback: nativePen ? () => 1 : nativeHistoryMenu ? callback => {
        deliverMenu = callback;
        return 1;
      } : undefined,
      invoke(command, args) {
        if (command === "probe_note" && !captureProbes) {
          return Promise.resolve({ ...args, sameBase: true, current: null });
        }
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
  if (nativePen) globalThis.isTauri = true;
  const app = createApp(App);
  app.mount(root);
  const nodes = () => [...descendants(root)];
  return {
    calls, nodes, dispatch,
    captureProbes() { captureProbes = true; },
    get listeners() { return new Map([...listeners].map(([type, entries]) => [type, entries[0]])); },
    frame() {
      const pending = [...frames.values()];
      frames.clear();
      for (const callback of pending) callback();
      return nextTick();
    },
    menuStates,
    menuAction(generation, redo = false) { deliverMenu({ payload: { generation, redo } }); },
    resize(width) { viewport = width; return dispatch("resize"); },
    submitSearch(phrase) {
      const input = nodes().find(node => node.props.id === "notebook-search");
      if (phrase !== undefined) {
        input.props.onInput({ target: { value: phrase } });
      }
      return input.parent.props.onSubmit({ preventDefault() {} });
    },
    protectClose() { return app._instance.exposed.protectClose(); },
    requestClose() { return app._instance.exposed.requestClose(); },
    get focused() { return focused; },
    get selectedNode() { return selectedNode; },
    button(label) {
      const button = nodes().find(n => n.tag === "button" && (n.props["aria-label"] ?? n.text) === label);
      assert.ok(button, `missing button: ${label}`);
      return button;
    },
    unmount() {
      app.unmount();
      if (nativePen) delete globalThis.isTauri;
      delete globalThis.window;
      assert.equal(listeners.size, 0);
      assert.equal(frames.size, 0);
    },
  };
}

const selection = (session, paths = [], diagnosticCount = 0) => ({
  session, paths, diagnosticCount, label: "Fictional Notebook",
});

async function splitChoice(ui, current, target) {
  await ui.button("Actions for " + current).props.onClick();
  await ui.button("Split").props.onClick();
  const filter = ui.nodes().find(node => node.props.id === "split-note-filter");
  filter.props.onInput({ target: { value: target } });
  await nextTick();
  return ui.button("Split with " + target);
}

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

export {
  mount, selection, renderedText, rendererModule, editableNote, splitChoice,
  macKeys, linuxKeys, editorKey, historyInput, editInput,
};
