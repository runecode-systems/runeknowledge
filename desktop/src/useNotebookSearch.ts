import { nextTick, ref, shallowRef } from "vue";
import { searchNotebook, showSource, type Note, type SearchResults } from "./notebook";

interface SearchWorkspace {
  session: () => string | undefined;
  navigationBlocked: () => boolean;
  beginRead: () => number;
  readRequest: () => number;
  nextReadOrder: () => number;
  clearNote: () => void;
  prepareSource: (path: string) => void;
  acceptSource: (note: Note, mode: "read" | "source") => void;
  invalidateNotebook: () => Promise<void>;
  getScroll: () => number;
  setScroll: (scroll: number) => void;
  focusSource: (hasLine: boolean) => void;
  focusSelectedResult: () => void;
}

export function useNotebookSearch(workspace: SearchWorkspace) {
  const query = ref("");
  const submittedQuery = ref("");
  const results = shallowRef<(SearchResults & { phrase: string }) | null>(null);
  const resultsVisible = ref(false);
  const searching = ref(false);
  const openingSource = ref(false);
  const searchError = ref("");
  const selectedResult = ref<number | null>(null);
  const sourceMatch = shallowRef<{ line: number; phrase: string } | null>(null);

  let searchOrder = 0;
  let resultsScroll = 0;

  function resetSearch() {
    cancelSource();
    ++searchOrder;
    query.value = "";
    submittedQuery.value = "";
    results.value = null;
    resultsVisible.value = false;
    searching.value = false;
    searchError.value = "";
    selectedResult.value = null;
    resultsScroll = 0;
  }

  function cancelSource() {
    sourceMatch.value = null;
    openingSource.value = false;
  }

  function leaveResults() {
    if (searching.value) {
      ++searchOrder;
      searching.value = false;
    }
    selectedResult.value = null;
    resultsVisible.value = false;
    cancelSource();
  }

  async function search(phrase: string) {
    const session = workspace.session();
    if (workspace.navigationBlocked() || session === undefined) return;
    workspace.clearNote();
    const request = ++searchOrder;
    const isCurrent = () => request === searchOrder && workspace.session() === session;
    submittedQuery.value = phrase;
    query.value = phrase;
    results.value = null;
    selectedResult.value = null;
    resultsVisible.value = true;
    searching.value = true;
    searchError.value = "";
    workspace.setScroll(0);
    try {
      const reply = await searchNotebook(session, request, phrase);
      if (!isCurrent()) return;
      if (reply.session !== session || reply.generation !== request) throw new Error("Unexpected search");
      results.value = { ...reply, phrase };
    } catch (error) {
      if (!isCurrent()) return;
      if (error === "notebook_changed" || error === "inactive_session") {
        await workspace.invalidateNotebook();
      } else {
        searchError.value = error === "invalid_search"
          ? "Enter a phrase of 1–96 UTF-8 bytes with non-whitespace text and no control characters."
          : "Could not search this Notebook. Try Search again.";
      }
    } finally {
      if (isCurrent()) searching.value = false;
    }
  }

  async function openSource(ordinal: number) {
    const current = results.value;
    const hit = current?.hits[ordinal];
    if (workspace.navigationBlocked() || !resultsVisible.value || !current || !hit
      || workspace.session() !== current.session) return;
    workspace.prepareSource(hit.path);
    const { session, generation } = current;
    const line = hit.kind === "body" ? hit.line : null;
    const request = workspace.beginRead();
    const isCurrent = () => request === workspace.readRequest() && results.value === current
      && workspace.session() === session;
    selectedResult.value = ordinal;
    resultsScroll = workspace.getScroll();
    sourceMatch.value = null;
    openingSource.value = true;
    searchError.value = "";
    try {
      const reply = await showSource(session, generation, ordinal, workspace.nextReadOrder());
      if (!isCurrent()) return;
      if (reply.session !== session || reply.generation !== generation || reply.ordinal !== ordinal
        || reply.path !== hit.path || reply.line !== line) throw new Error("Unexpected source");
      workspace.acceptSource(reply, line === null ? "read" : "source");
      resultsVisible.value = false;
      const match = line === null ? null : { line, phrase: current.phrase };
      sourceMatch.value = match;
      await nextTick();
      if (isCurrent() && !workspace.navigationBlocked() && sourceMatch.value === match) {
        if (line === null) workspace.setScroll(0);
        workspace.focusSource(line !== null);
      }
    } catch (error) {
      if (!isCurrent()) return;
      if (error === "notebook_changed" || error === "inactive_session") {
        await workspace.invalidateNotebook();
      } else {
        searchError.value = error === "source_changed"
          ? "The source changed or is unavailable. Search again to refresh the results."
          : "Could not verify this source. Search again to refresh the results.";
      }
    } finally {
      if (isCurrent()) openingSource.value = false;
    }
  }

  async function backToResults() {
    if (workspace.navigationBlocked() || !results.value || selectedResult.value === null) return;
    workspace.clearNote();
    const request = workspace.readRequest();
    query.value = submittedQuery.value;
    resultsVisible.value = true;
    await nextTick();
    if (request !== workspace.readRequest() || !resultsVisible.value || workspace.navigationBlocked()) return;
    workspace.setScroll(resultsScroll);
    workspace.focusSelectedResult();
  }

  return {
    query, submittedQuery, results, resultsVisible, searching, openingSource, searchError,
    selectedResult, sourceMatch, search, openSource, backToResults, resetSearch, cancelSource, leaveResults,
  };
}
