<script setup lang="ts">
import { ref } from "vue";
import type { useNotebookSearch } from "./useNotebookSearch";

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
      <p v-if="results.truncated" role="status">More matches exist. Search is limited to the first 50 matching lines.</p>
      <p v-if="!results.hits.length" role="status">{{ results.incomplete
        ? 'No matches could be shown.' : 'No matches in this Notebook.' }}</p>
      <ol v-else ref="resultsList" class="search-results" aria-label="Matching source lines">
        <li v-for="(hit, ordinal) in results.hits" :key="ordinal">
          <p class="path-label"><bdi>{{ hit.path }}</bdi> · Line {{ hit.line }}</p>
          <p class="search-excerpt" dir="auto">{{ hit.excerpt }}</p>
          <button class="control" type="button" :aria-current="selectedResult === ordinal ? 'true' : undefined"
            :aria-label="`Show source: ${hit.path}, line ${hit.line}`"
            :disabled="navigationBlocked" @click="openSource(ordinal)">Show source</button>
        </li>
      </ol>
    </template>
  </div>
</template>
