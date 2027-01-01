# Search and index commands

See [build instructions](../../README.md#experimental-cli-from-source) and
[manual search and index checks](../manual-tests/search.md).

## Search a Notebook

Use `rkn search ROOT PHRASE` to find a literal phrase in one Notebook.

Each row contains the exact Notebook-relative path, one-based line number, and
excerpt around the first match on that line, separated by tabs. Supply one
UTF-8 argument of 1 to 96 bytes with at least one non-whitespace character.
Terminal controls, Unicode
line separators, and directional formatting controls are rejected in phrases.
Matching is case-sensitive, preserves spaces, and uses the original text without
Unicode normalization. Search checks all Markdown source, including frontmatter
and fenced code, regardless of note IDs. It accepts LF, CRLF, and an
unterminated final line. Each matching line contributes at most one row.

Search uses the same read-only inspection as [`list`](notebook.md#list-notes)
and keeps at most 50 matches in UTF-8 byte order by path, then numeric line
order. Excerpts include up to 24 rendered bytes before the match and fit
within 160 UTF-8 bytes. `…` marks
omitted context and `�` replaces terminal controls, Unicode line separators,
and directional formatting controls. Search skips paths containing those
characters and reports them on stderr. Inspection still reads each eligible
file in full and retains pending directories and diagnostics, so total memory
and elapsed time depend on the Notebook.

| `search` exit code | Meaning |
| --- | --- |
| 0 | Complete search. If there are no matches, stderr says `rkn: no matches`. |
| 1 | Inspection incomplete, results truncated, or both. Stdout contains the valid rows found. Stderr reports each condition and describes skipped entries. An empty partial result reports no matches in inspected files. |
| 2 | Invalid arguments, invalid phrase, or unsafe root |
| 4 | Root identity changed during inspection |
| 5 | Fatal filesystem or output error |

Exactly 50 matching lines fit. Truncation means at least 51 matching lines
were found in inspected files.

## Rebuild and verify an external index

The index commands are available in the macOS arm64 developer preview. Use an
absolute index file path under an existing directory outside the Notebook. Both
path hierarchies must contain real directories on a trusted, stable local
filesystem.

`rkn index rebuild ROOT INDEX_FILE` publishes a snapshot and
`rkn index verify ROOT INDEX_FILE` checks its freshness. The index uses
bundled SQLite.

`rebuild` scans Markdown completely, builds and validates a SQLite/FTS5 image
in memory, then checks the source again before publishing. It stages and syncs
a private file in the cache directory. Publication is atomic and requires an
absent destination or a validated generation bound to the same canonical
Notebook path and directory identity. An incomplete source or failed
pre-publication check preserves the previous file.

`verify` checks the cache read-only and compares its exact manifest against
fresh Markdown. Both commands leave the Notebook untouched. The cache contains
plaintext copies of Markdown, including original line endings, and indexed
lines. Published files use mode `0600`. A scan stops when Markdown contents
and traversed relative paths would exceed 16 MiB. The SQLite image is limited
to 64 MiB. Line count and content affect cache size and memory use.
`rkn search` continues to scan Markdown directly.

| Exit | Stdout | Meaning |
| --- | --- | --- |
| 0 | `rebuilt` or `current` | Published a generation or verified that it matches the Notebook |
| 1 | `unusable` | Missing cache during verification, or a foreign, incompatible, corrupt or obstructed cache |
| 1 | Empty | Incomplete Notebook inspection with diagnostics on stderr |
| 2 | Empty | Invalid arguments, unsafe path, or image size limit exceeded during construction |
| 3 | Empty | Cache directory busy during rebuild |
| 4 | `stale` | A usable cache differs from the current Markdown |
| 4 | Empty | An observed change invalidated the operation |
| 5 | Empty where possible | Filesystem, cache construction, or output failure. If publication succeeded and the acknowledgement failed, stderr reports that the index was published. |
| 6 | Empty | Publication outcome unknown |
| 7 | Empty | Publication succeeded with durability unconfirmed |

For an unusable cache, choose a new absent path or deliberately remove the
unwanted file separately. Unexpected journals, WAL and shared-memory sidecars
are left alone. After an unknown or unconfirmed publication, run `verify`
before retrying. Rebuilds cooperate through a lock on the cache directory.
Independent edits and path changes can still race the final checks. The
filesystem contract requires trusted directories and a stable path hierarchy.

## Search the last rebuild snapshot

`rkn index search ROOT INDEX_FILE PHRASE` is an opt-in, read-only search of the
last successfully rebuilt snapshot. Edits, renames, and deletions appear in
indexed results after a rebuild. Until then the cache can return stale paths
and private content. Use `rkn search ROOT PHRASE` to search live Markdown.

The indexed command binds the entire argument as one SQLite FTS5 `unicode61`
token phrase. It matches consecutive whole tokens on one line and folds case
and many Latin diacritics. Punctuation usually separates tokens, including
quotes and `*`. FTS operators and prefix syntax have no special meaning in the
argument. Punctuation-only phrases have no matches, and contiguous CJK text
can form a single token. The same 1–96 byte phrase rules as live search apply.

Each row has a relative path, one-based line number, and terminal-safe snippet
of at most 160 UTF-8 bytes, separated by tabs. Results are ordered by path and
line, and each matching line appears once. A complete search exits 0 and
reports `rkn: no matches` on stderr when empty. With more than 50 matches,
stdout contains the first 50 and stderr reports truncation with exit 1. An
unusable cache, including a missing or wrong-Notebook cache, also exits 1 with
a diagnostic and empty stdout. Unsafe arguments or paths exit 2, an observed
generation change exits 4, and filesystem or output errors exit 5. Search
validates the existing cache before returning results. It never rebuilds the
cache or falls back to Markdown.

## Structured retrieval

Append `--json` to `rkn search ROOT PHRASE`,
`rkn index search ROOT INDEX_FILE PHRASE`, or `rkn backlinks ROOT NOTE_ID`.
Each invocation with this syntax writes one newline-terminated JSON object to
stdout. Its integer `schema` is `1` and its `mode` is `literal`, `indexed`,
or `backlinks`, respectively. Indexed JSON queries use the same snapshot and
token matching as plain indexed queries and never fall back to live search.

A result has `ok: true`, Boolean `partial` and `truncated` fields, and a
`hits` array. Each hit has a Notebook-relative `path` and a one-based `line`.
Search hits also have an `excerpt` that can contain the query text. Multiple
hits can share a path. JSON uses the same ordering, 50-hit cap, and excerpt
limits as plain output. `partial` marks incomplete inspection
when literal search can still return results. `truncated` marks that the hit
cap omitted matches. Either flag yields exit 1. A complete result has both
flags set to false and exits 0, including when `hits` is empty.

A failure has `ok: false` and an `error` object containing only a fixed
`code`. Exit 1 covers `missing_id`, `duplicate_id`, `incomplete`, and
`unusable_index`. Exit 2 covers `invalid_input` and `index_unavailable`
on platforms without index support. Other codes are `unavailable` (3 for
busy or 5 for missing or inaccessible filesystem entries), `stale` (4),
and `io_error` (5). Failure responses omit diagnostic details, duplicate
candidate paths, and query arguments. Stderr is empty for these responses.
If writing the response fails, stdout may be incomplete and the CLI emits a
fixed stderr message and exits 5. Other argument shapes follow the usual CLI
usage handling.

## Small timing comparison

On a macOS arm64 Mac mini using the offline debug build, two synthetic
Notebooks contained 100 and 1,000 eight-line notes. Both commands returned
identical output for one whole-token hit and one miss. The table gives median
elapsed milliseconds over five warmed CLI invocations per query and mode,
with the mode order alternated. The rebuild column is one separate run.

| Notes | Live hit | Indexed hit | Live miss | Indexed miss | Rebuild |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 4.97 | 4.54 | 5.53 | 4.87 | 22.73 |
| 1,000 | 31.43 | 17.85 | 31.08 | 17.86 | 102.45 |

Separate instrumentation in a temporary CLI build measured SQLite image
validation at 2.28–4.41 ms for 100 notes and 15.83–15.89 ms for 1,000 notes
(hit and miss medians). `MATCH` and result collection took 0.05–0.12 ms.
These phase timings exclude process startup, filesystem checks, image loading
from disk, and terminal output. Reading and validating the full image on every
indexed invocation can dominate the query. Performance varies with the
Notebook, cache size, and machine.
