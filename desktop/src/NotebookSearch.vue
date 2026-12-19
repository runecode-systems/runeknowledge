<script setup lang="ts">
import { h, ref } from "vue";
import MarkedText from "./MarkedText";
import type { SearchHit } from "./notebook";
import type { useNotebookSearch } from "./useNotebookSearch";

function ResultPath({ path, phrase, kind }: { path: string; phrase: string; kind: SearchHit["kind"] }) {
  const parts = path.split("/");
  return parts.flatMap((part, index) => {
    const matchField = index === parts.length - 1 ? "filename" : "folder";
    return [index ? "/" : "", kind === matchField ? h(MarkedText, { text: part, phrase }) : part];
  });
}

const props = defineProps<{
  state: ReturnType<typeof useNotebookSearch>;
  navigationBlocked: boolean;
}>();

const {
  query, submittedQuery, results, resultsVisible, searching, openingSource,
  searchError, selectedResult, search, openSource, backToResults,
} = props.state;
const resultsList = ref<HTMLOListElement | null>(null);
const searchInput = ref<HTMLInputElement | null>(null);

function focusSelectedResult() {
  const button = resultsList.value?.querySelector<HTMLButtonElement>('[aria-current="true"]');
  (button ?? searchInput.value)?.focus({ preventScroll: true });
}

defineExpose({ focusSelectedResult });
</script>

<template>
  <form class="notebook-search" @submit.prevent="search(query)">
    <label for="notebook-search">Search this Notebook</label>
    <input id="notebook-search" ref="searchInput" :value="query" type="search"
      @input="query = ($event.target as HTMLInputElement).value"
      :disabled="navigationBlocked" autocomplete="off" />
    <button class="control" type="submit" :disabled="navigationBlocked">Search</button>
  </form>
  <button v-if="!resultsVisible && selectedResult !== null && results" class="control" type="button"
    :disabled="navigationBlocked" @click="backToResults">Back to results</button>
  <div v-if="resultsVisible">
    <h2>Search results</h2>
    <p role="status">{{ searching ? 'Searching this Notebook…' : openingSource ? 'Verifying source…' : '' }}</p>
    <p v-if="searchError" role="alert">{{ searchError }}</p>
    <button v-if="searchError && results" class="control" type="button"
      :disabled="navigationBlocked" @click="search(submittedQuery)">Search again</button>
    <template v-if="results">
      <p v-if="results.incomplete" role="status">Search incomplete. Some notes or matches could not be included.</p>
      <p v-if="results.truncated" role="status">More matches exist. Search is limited to the first 50 matches.</p>
      <p v-if="!results.hits.length" role="status">{{ results.incomplete
        ? 'No matches could be shown.' : 'No matches in this Notebook.' }}</p>
      <ol v-else ref="resultsList" class="search-results" aria-label="Notebook search matches">
        <li v-for="(hit, ordinal) in results.hits" :key="ordinal">
          <p class="path-label"><bdi><ResultPath :path="hit.path" :phrase="results.phrase" :kind="hit.kind" /></bdi> ·
            {{ hit.kind === 'body' ? 'Line ' + hit.line : hit.kind === 'filename' ? 'Filename match' : 'Folder match' }}
          </p>
          <p v-if="hit.kind === 'body'" class="search-excerpt" dir="auto"><MarkedText :text="hit.excerpt" :phrase="results.phrase" /></p>
          <button class="control" type="button" :aria-current="selectedResult === ordinal ? 'true' : undefined"
            :aria-label="hit.kind === 'body' ? `Show source: ${hit.path}, line ${hit.line}` : `Open note: ${hit.path}`"
            :disabled="navigationBlocked" @click="openSource(ordinal)">{{ hit.kind === 'body' ? 'Show source' : 'Open note' }}</button>
        </li>
      </ol>
    </template>
  </div>
</template>
