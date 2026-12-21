import { nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import type { Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { splitsSurrogate, type EditorBinding, type EditorState } from "./markdown-edit";
import { encode } from "./sketch-svg";
import type { Stroke } from "./sketch-ink";
import { readInk } from "./read-ink";
import { textareaInkAnchor } from "./ink-window";
import { inkPlacementLines, placementProblem, type InkPosition } from "./ink-placement";
import { isSketchAsset, sketchAt, sketchReference, validInkTitle, type InkReference, type SketchNotice, type SketchTarget } from "./sketch-reference";

export type InkPlacement = InkPosition & {
  target: SketchTarget;
  source: string;
  undo: EditorBinding["history"]["undo"];
  redo: EditorBinding["history"]["redo"];
};

interface SketchEdit {
  input: HTMLTextAreaElement;
  target: SketchTarget;
  before: EditorState;
  reference?: InkReference;
  attachedText?: string;
  trigger: HTMLElement;
  anchor?: { left: number; top: number; bottom: number };
}

const uncertain = "Could not confirm that ink was added. Check the note’s folder for a new rkn-sketch-*.svg before trying again.";

function publicationError(error: unknown) {
  // Only the native errors known to precede publication can give retry advice.
  switch (error) {
    case "source_changed":
    case "stale_sketch_snapshot":
      return "The note revision changed. Reopen the note from disk before adding ink.";
    case "notebook_changed":
    case "inactive_session":
    case "unlisted_path":
      return "The original note is unavailable. Reopen the Notebook and note before adding ink.";
    case "picker_busy":
    case "sketch_busy":
      return "Ink storage is busy. Wait a moment, then try Add to note again.";
    case "invalid_sketch":
      return "The ink could not be added as drawn. Erase some ink or undo a stroke before trying again.";
    case "sketch_name_exists":
      return "The generated SVG name already exists. Choose Add to note again to use a new name.";
    case "internal":
      return "The ink service is unavailable. Reopen the Notebook before trying again.";
    case "sketch_unavailable":
      return "Could not write the ink. Check that the note’s folder is available and writable before trying again.";
    default:
      return uncertain;
  }
}

export function useEditorSketch(
  binding: EditorBinding,
  field: Ref<HTMLTextAreaElement | null>,
  currentBinding: () => boolean,
  snapshot: () => EditorState,
  apply: (before: EditorState, after: EditorState) => void,
  report: (notice: SketchNotice) => void,
) {
  const edit = shallowRef<SketchEdit>();
  const strokes = shallowRef<readonly Stroke[]>();
  const panel = ref<HTMLElement | null>(null);
  const title = ref("Ink");
  const local = shallowRef<ReadonlyMap<string, readonly Stroke[]>>(new Map());
  function setPanel(element: HTMLElement | null) { panel.value = element; }
  const toggle = ref<HTMLButtonElement | null>(null);
  const publishing = ref(false);
  const stale = ref(false);
  const status = ref("");
  const writable = binding.writable;

  function matches(origin: SketchEdit) {
    const { input, target, before } = origin;
    if (field.value !== input || !input.isConnected || !currentBinding() || binding.sketchTarget !== target
      || input.value !== before.text || binding.text !== before.text) return false;
    const { start, end, direction } = snapshot().selection;
    return start === before.selection.start && end === before.selection.end
      && direction === before.selection.direction;
  }

  function focused(origin: SketchEdit) {
    const document = origin.input.ownerDocument;
    return document.hasFocus() && !!panel.value?.contains(document.activeElement);
  }

  function checkAnchor() {
    // A close attempt pauses writes. Keep idle ink, but retire any pending IPC.
    if (edit.value && !stale.value
      && (!matches(edit.value) || (!writable() && (publishing.value || !strokes.value)))) {
      stale.value = true;
      if (!publishing.value && status.value !== uncertain) status.value = "";
    }
  }

  watch(() => [currentBinding(), binding.sketchTarget, binding.text, writable(), binding.history.undo, binding.history.redo],
    checkAnchor, { flush: "sync" });

  function close() {
    edit.value = undefined;
    strokes.value = undefined;
    publishing.value = false;
    status.value = "";
  }
  onMounted(() => window.addEventListener("blur", losePublicationFocus));
  onBeforeUnmount(() => {
    window.removeEventListener("blur", losePublicationFocus);
    close();
  });

  async function open(selected?: InkReference, trigger?: HTMLElement, placement?: InkPlacement) {
    const input = field.value;
    const target = binding.sketchTarget;
    if (edit.value || !input || !target || !currentBinding() || !writable() || input.value !== binding.text) return;
    status.value = "";
    let reference: InkReference | undefined;
    if (placement) {
      if (target !== placement.target || placement.source !== binding.text || binding.history.undo !== placement.undo
        || binding.history.redo !== placement.redo
        || placementProblem(placement.source, inkPlacementLines(placement.source), placement)) return;
      input.setSelectionRange(placement.from, placement.to);
    } else if (selected) {
      reference = sketchAt(binding.text, { ...snapshot().selection, start: selected.from, end: selected.to });
      if (!reference || reference.asset !== selected.asset) return;
      input.setSelectionRange(reference.from, reference.to);
    } else {
      const { selection } = snapshot();
      reference = sketchAt(binding.text, selection);
      // Direct Add Ink never consumes selected prose. Adding at the caret
      // follows the same source rules as choosing a point through Insert.
      if (!reference) {
        const caret = { from: selection.end, to: selection.end };
        const problem = placementProblem(binding.text, inkPlacementLines(binding.text), caret);
        if (problem) { status.value = problem; return; }
        if (selection.start !== selection.end) input.setSelectionRange(caret.from, caret.to);
      }
    }
    const before = snapshot();
    const { start, end } = before.selection;
    if (splitsSurrogate(before.text, start) || splitsSurrogate(before.text, end)) return;
    const entry = trigger ?? input;
    if (trigger) trigger.focus({ preventScroll: true });
    else if (input.ownerDocument.activeElement !== input) toggle.value?.focus({ preventScroll: true });
    const active = input.ownerDocument.activeElement;
    if (active !== input && active !== (trigger ?? toggle.value)) return;

    const anchor = placement?.anchor ?? trigger?.getBoundingClientRect?.() ?? textareaInkAnchor(input) ?? toggle.value?.getBoundingClientRect?.();
    const attachedText = reference?.anchor ?? (placement && start !== end ? before.text.slice(start, end) : undefined);
    const origin = { input, target, before, reference, attachedText, anchor, trigger: entry };
    const cached = reference && local.value.get(reference.asset);
    edit.value = origin;
    title.value = reference?.title ?? "Ink";
    stale.value = false;
    strokes.value = cached ?? (reference ? undefined : []);
    status.value = reference && !cached ? "Opening ink…" : "";
    await nextTick();
    if (edit.value !== origin) return;
    if (stale.value || !writable() || !matches(origin) || input.ownerDocument.activeElement !== active) {
      close();
      return;
    }
    panel.value?.focus({ preventScroll: true });
    if (!reference || cached || !focused(origin)) return;

    try {
      const result = await readInk(target, reference.asset,
        () => edit.value === origin && !stale.value && writable() && matches(origin));
      if (edit.value !== origin || stale.value || !writable() || !matches(origin)) return;
      strokes.value = result;
      status.value = "";
    } catch (error) {
      if (edit.value === origin && !stale.value && writable() && matches(origin)) {
        status.value = error === "sketch_not_linked"
          ? "Save the note before reopening this ink."
          : "Could not open this ink for the current note revision.";
      }
    }
  }

  function cancel() {
    const origin = edit.value;
    if (origin && !stale.value && writable() && matches(origin) && focused(origin)) {
      origin.trigger.focus({ preventScroll: true });
    }
    close();
  }

  function losePublicationFocus() {
    if (publishing.value) stale.value = true;
  }

  async function publish(ink: readonly Stroke[]) {
    const origin = edit.value;
    if (!origin || !strokes.value || publishing.value) return;
    checkAnchor();
    if (stale.value || !writable() || !validInkTitle(title.value)) return;
    if (!focused(origin)) {
      if (status.value !== uncertain) {
        status.value = "Focus the ink window, then choose Add to note again.";
      }
      return;
    }
    publishing.value = true;
    status.value = "Adding ink…";
    const submittedTitle = title.value;
    let asset: string;
    let reference: string;
    try {
      const { session, path, revision } = origin.target;
      const result = await invoke<{ asset: string }>("publish_sketch", {
        session, path, revision, svg: encode(ink),
      });
      if (!isSketchAsset(result?.asset) || result.asset === origin.reference?.asset) {
        throw new Error("Unexpected sketch asset");
      }
      asset = result.asset;
      reference = sketchReference(asset, submittedTitle, origin.attachedText);
    } catch (error) {
      await nextTick();
      const message = publicationError(error);
      if (edit.value === origin) {
        stale.value ||= !writable() || !matches(origin) || !focused(origin);
        publishing.value = false;
        status.value = !stale.value || message === uncertain ? message : "";
      } else if (message === uncertain) {
        report({ path: origin.target.path, message });
      }
      return;
    }

    // Flush pending pane changes before checking the actual rendered textarea and focus.
    await nextTick();
    if (edit.value !== origin || stale.value || !writable() || !matches(origin) || !focused(origin)) {
      report({ path: origin.target.path, reference });
      if (edit.value === origin) {
        publishing.value = false;
        status.value = "Ink was added to disk. Copy the reference shown for the original note, then save that note.";
        stale.value = true;
      }
      return;
    }
    const cache = new Map(local.value);
    cache.set(asset, ink);
    if (cache.size > 16) cache.delete(cache.keys().next().value!);
    local.value = cache;
    const { before } = origin;
    const from = origin.reference?.from ?? before.selection.start;
    const to = origin.reference?.to ?? before.selection.end;
    const cursor = from + reference.length;
    const scroll = origin.input.scrollTop;
    close();
    apply(before, {
      text: before.text.slice(0, from) + reference + before.text.slice(to),
      selection: { ...before.selection, start: cursor, end: cursor, direction: "none", scroll },
    });
  }

  return { edit, strokes, panel, setPanel, toggle, title, local, publishing, stale, status, open, cancel, publish, checkAnchor, losePublicationFocus };
}
