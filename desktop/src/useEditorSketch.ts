import { nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import type { Ref } from "vue";
import { invoke } from "@tauri-apps/api/core";
import { splitsSurrogate, type EditorBinding, type EditorState } from "./markdown-edit";
import { decode, encode, type Stroke } from "./sketch-ink";
import { isSketchAsset, sketchAt, sketchReference, type SketchNotice, type SketchTarget } from "./sketch-reference";

interface SketchEdit {
  input: HTMLTextAreaElement;
  target: SketchTarget;
  before: EditorState;
  reference: ReturnType<typeof sketchAt>;
}

const uncertain = "Could not confirm sketch publication. Check the note’s folder for a new rkn-sketch-*.svg before trying again.";

function publicationError(error: unknown) {
  // Only the native errors known to precede publication can give retry advice.
  switch (error) {
    case "source_changed":
    case "stale_sketch_snapshot":
      return "The note revision changed. Reopen the note from disk before publishing a sketch.";
    case "notebook_changed":
    case "inactive_session":
    case "unlisted_path":
      return "The original note is unavailable. Reopen the Notebook and note before publishing a sketch.";
    case "sketch_busy":
      return "Sketch publication is busy. Wait a moment, then choose Publish sketch again.";
    case "invalid_sketch":
      return "The sketch could not be published as drawn. Erase some ink or undo a stroke before trying again.";
    case "sketch_name_exists":
      return "The generated SVG name already exists. Choose Publish sketch again to use a new name.";
    case "internal":
      return "The sketch service is unavailable. Reopen the Notebook before trying again.";
    case "sketch_unavailable":
      return "Could not write the sketch. Check that the note’s folder is available and writable before trying again.";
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

  async function open() {
    const input = field.value;
    const target = binding.sketchTarget;
    if (edit.value || !input || !target || !currentBinding() || !writable() || input.value !== binding.text) return;
    const before = snapshot();
    const { start, end } = before.selection;
    if (splitsSurrogate(before.text, start) || splitsSurrogate(before.text, end)) return;
    if (input.ownerDocument.activeElement !== input) toggle.value?.focus({ preventScroll: true });
    const active = input.ownerDocument.activeElement;
    if (active !== input && active !== toggle.value) return;

    const reference = sketchAt(before.text, before.selection);
    const origin = { input, target, before, reference };
    edit.value = origin;
    stale.value = false;
    strokes.value = reference ? undefined : [];
    status.value = reference ? "Reading sketch…" : "";
    await nextTick();
    if (edit.value !== origin) return;
    if (stale.value || !writable() || !matches(origin) || input.ownerDocument.activeElement !== active) {
      close();
      return;
    }
    panel.value?.focus({ preventScroll: true });
    if (!reference || !focused(origin)) return;

    try {
      const { session, path, revision } = target;
      const result = await invoke<{ svg: string }>("read_sketch", { session, path, revision, asset: reference.asset });
      if (edit.value !== origin || stale.value || !writable() || !matches(origin)) return;
      strokes.value = decode(result?.svg);
      status.value = "";
    } catch (error) {
      if (edit.value === origin) {
        status.value = error === "sketch_not_linked"
          ? "Save the note before reopening this sketch."
          : "Could not open this sketch for the current note revision.";
      }
    }
  }

  function cancel() {
    const origin = edit.value;
    if (origin && !stale.value && writable() && matches(origin) && focused(origin)) {
      origin.input.focus({ preventScroll: true });
    }
    close();
  }

  function losePublicationFocus() {
    if (publishing.value) stale.value = true;
  }

  function leavePanel(event: FocusEvent) {
    if (!panel.value?.contains(event.relatedTarget as Node | null)) losePublicationFocus();
  }

  async function publish(ink: readonly Stroke[]) {
    const origin = edit.value;
    if (!origin || !strokes.value || publishing.value) return;
    checkAnchor();
    if (stale.value || !writable()) return;
    if (!focused(origin)) {
      if (status.value !== uncertain) {
        status.value = "Focus the sketch editor, then choose Publish sketch again.";
      }
      return;
    }
    publishing.value = true;
    status.value = "Publishing sketch…";

    let reference: string;
    try {
      const { session, path, revision } = origin.target;
      const result = await invoke<{ asset: string }>("publish_sketch", {
        session, path, revision, svg: encode(ink),
      });
      if (!isSketchAsset(result?.asset) || result.asset === origin.reference?.asset) {
        throw new Error("Unexpected sketch asset");
      }
      reference = sketchReference(result.asset);
    } catch (error) {
      await nextTick();
      if (edit.value === origin) {
        stale.value ||= !writable() || !matches(origin) || !focused(origin);
        publishing.value = false;
        const message = publicationError(error);
        status.value = !stale.value || message === uncertain ? message : "";
      }
      return;
    }

    // Flush pending pane changes before checking the actual rendered textarea and focus.
    await nextTick();
    if (edit.value !== origin || stale.value || !writable() || !matches(origin) || !focused(origin)) {
      report({ path: origin.target.path, reference });
      if (edit.value === origin) {
        publishing.value = false;
        status.value = "Sketch published. Copy the reference shown for the original note, then save that note.";
        stale.value = true;
      }
      return;
    }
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

  return { edit, strokes, panel, toggle, publishing, stale, status, open, cancel, publish, checkAnchor, leavePanel };
}
