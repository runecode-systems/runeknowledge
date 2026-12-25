import { watch, type Ref } from "vue";
import { probeNote } from "./notebook";
import type { EditorDocument } from "./useNotebookDocuments";

export function useDocumentViews(
  activeDocument: Ref<EditorDocument | undefined>,
  besideDocument: Ref<EditorDocument | undefined>,
  findDocument: (path: string) => EditorDocument | undefined,
  acknowledge: <T>(request: Promise<T>) => Promise<T>,
  invalidateNotebook: () => Promise<void>,
) {
  const viewGenerations = new WeakMap<EditorDocument, number>();
  const offerRequests = new WeakMap<EditorDocument, symbol>();
  const probes = new WeakMap<EditorDocument, number>();
  const viewGeneration = (doc: EditorDocument) => viewGenerations.get(doc) ?? 0;
  watch([activeDocument, besideDocument], (current, previous) => {
    for (const doc of previous) {
      if (!doc || current.includes(doc)) continue;
      viewGenerations.set(doc, viewGeneration(doc) + 1);
      if (offerRequests.delete(doc)) doc.recovering = false;
      doc.observed = undefined;
      if (doc.draft?.result) doc.external = null;
    }
  }, { flush: "sync" });

  function ownsView(doc: EditorDocument, path: string, generation: number) {
    return findDocument(path) === doc && viewGeneration(doc) === generation
      && (activeDocument.value === doc || besideDocument.value === doc);
  }

  async function checkExternal(doc: EditorDocument, refresh = false) {
    const current = doc.draft;
    if (!current || doc.saving || doc.recovering || doc.composing
      || (current.result && current.result !== "external")) return;
    const generation = viewGeneration(doc);
    if (probes.get(doc) === generation) return;
    probes.set(doc, generation);
    const isCurrent = () => ownsView(doc, current.path, generation) && doc.draft === current
      && !doc.saving && !doc.recovering && !doc.composing;
    if (refresh) doc.observed = undefined;
    try {
      const reply = await acknowledge(probeNote(current.session, current.path, current.revision));
      if (!isCurrent()) return;
      if (reply.session !== current.session || reply.path !== current.path || reply.revision !== current.revision) {
        throw new Error("Unexpected source identity");
      }
      if (reply.sameBase && !current.result) {
        if (refresh) doc.status = "The on-disk Markdown still matches the editing base.";
        return;
      }
      doc.observed = { content: reply.sameBase ? current.original : reply.current };
      doc.draft = { ...current, result: "external" };
      doc.status = reply.sameBase
        ? "The editing base is present again. Review the note before starting a new edit."
        : "The note changed outside RuneKnowledge. Your local draft has been kept.";
    } catch (error) {
      if (!isCurrent()) return;
      doc.observed = { content: null };
      doc.draft = { ...current, result: "external" };
      doc.status = "Could not verify the current note. Your local draft has been kept.";
      if (error === "notebook_changed" || error === "inactive_session") void invalidateNotebook();
    } finally {
      if (probes.get(doc) === generation) probes.delete(doc);
    }
  }

  return { viewGeneration, ownsView, checkExternal, offerRequests };
}
