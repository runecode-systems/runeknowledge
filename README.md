# RuneKnowledge

RuneKnowledge is a local-first knowledge workspace designed to connect notes,
sketches, recordings, and decisions so you can trace a decision back to its
sources.

The design keeps notes in Markdown alongside original media and sketches in
standard formats. That way, you can read your notes and open or play the
originals with ordinary tools, even after uninstalling RuneKnowledge.

## Example future workflow

Take a Markdown note in a project notebook, add a sketch, and link a decision to
the moment it was discussed in a recording. Later, search the notebook and
follow the link back to that moment.

## v0.1 target and status

The first planned release is a standalone desktop app with offline capture,
editing, search, and recovery that require no account, server, or AI model.
RuneKnowledge is in early development. There is no public release yet.

- [Roadmap](docs/roadmap/overview.md)
- [Product scope](docs/roadmap/00-product-scope.md)
- [Architecture](docs/roadmap/01-architecture.md)
- [Delivery and verification](docs/roadmap/08-delivery-verification.md)

## Experimental CLI (from source)

The experimental `rkn` CLI is a developer preview you can try from a source
checkout. It lists and reads UTF-8 Markdown throughout an existing Notebook
directory, resolves experimental note IDs, finds backlinks in a subset of
Markdown, searches Markdown source for literal phrases, and supports byte-range
edits to direct Markdown children. The full
v0.1 headless CLI is planned.

Build with `cargo build --offline --locked --bin rkn` using Rust 1.97.1.
On macOS arm64 the build also needs a local C compiler and the locked Cargo
dependencies available offline. The index commands use bundled SQLite.

From the checkout, inspect the synthetic example notebook and pass a listed
path to `read`. [Example notebook](examples/)

```sh
notebook="$(pwd -P)/examples"
target/debug/rkn list "$notebook"
target/debug/rkn read "$notebook" 'Projects/Atlas/Meeting notes.md'
```

The example listing contains four notes.

```text
Inbox.md
Projects/Atlas/Decisions.md
Projects/Atlas/Meeting notes.md
Projects/Atlas/種.md
```

Use an absolute Notebook root made up of real directories. `list` and `read`
leave the Notebook contents and entries in place. `list` validates the contents
of each `.md` file and prints root-relative paths in UTF-8 byte order, one per
line. Quote paths with spaces when passing them to `read`. Regular files with
other extensions are skipped. Symlinks, special files, hard-linked Markdown,
unreadable entries, invalid Markdown encoding, and names with invalid UTF-8,
control characters or backslashes produce diagnostics on stderr.

For direct-child notes, `read` and `splice` accept exact filenames containing
control characters or non-UTF-8 bytes where the filesystem supports them.

| `list` exit code | Meaning |
| --- | --- |
| 0 | Complete inspection, including an empty Notebook |
| 1 | Partial inspection. Stdout contains the valid paths found and stderr describes skipped entries. |
| 2 | Invalid arguments or unsafe root |
| 4 | Root identity changed during inspection |
| 5 | Fatal filesystem or output error |

Use `rkn resolve <notebook> <note-id>` to find the current path of a note
after a rename within the selected Notebook. Run it against the same example
root.

```sh
target/debug/rkn resolve "$notebook" n42
# Projects/Atlas/Meeting notes.md
```

`resolve` uses the same read-only inspection as `list`. It prints a single
Notebook-relative path followed by a newline only when the complete inspection
finds exactly one match. A complete inspection with duplicates reports all
matching paths on stderr in UTF-8 byte order. An incomplete inspection reports
the affected entries on stderr and leaves stdout empty.

The frontmatter syntax is an experimental subset of YAML. A header begins on
the first line, optionally after a UTF-8 BOM, and opens and closes with a line
containing exactly `---`. It supports LF and CRLF and is limited to 8 KiB,
including both delimiters and their line endings when present, excluding the
BOM. If present, the single top-level `id: VALUE` field uses the same
case-sensitive token as the CLI argument. IDs contain 1 to 128 ASCII letters,
digits, underscores or hyphens, starting with a letter or digit.

Headers can also contain empty lines and flat fields such as `type: meeting`.
Each field uses an ASCII key starting with a letter and continuing with
letters, digits, underscores or hyphens, followed by a colon and a space.
Unrelated values can contain those same characters and spaces and start
with a letter or digit. Surrounding ASCII spaces in values are ignored.
Quoted fields, nested structures, comments, repeated IDs, keys such as
`ID`, and unterminated headers make inspection incomplete. Ordinary body
text, fenced examples outside frontmatter, and notes without an ID are
ignored for ID matching.

| `resolve` exit code | Meaning |
| --- | --- |
| 0 | Complete inspection with one match |
| 1 | ID absent, ID duplicated, or inspection incomplete. Stdout is empty. |
| 2 | Invalid arguments, invalid ID, or unsafe root |
| 4 | Root identity changed during inspection |
| 5 | Fatal filesystem or output error |

### Inspect relative Markdown backlinks

`rkn backlinks ROOT NOTE_ID` inspects one Notebook read-only. It first requires
a complete scan and a unique ID under the same frontmatter rules as `resolve`.
It then finds supported links whose relative path resolves to that note's
current scanned path. Moving a target leaves its old links unresolved until
their source paths are edited. The command derives results from live notes on
each run.

```sh
notebook="$(pwd -P)/examples"
target/debug/rkn backlinks "$notebook" n42
# Projects/Atlas/Decisions.md    5
```

Each row has the source Notebook-relative path and one-based line number
separated by a tab. Multiple links on a line yield one row. Rows are sorted
by UTF-8 path bytes and then by line number. LF and CRLF are supported, and
line numbers include frontmatter.

The experimental recognizer supports single-line inline links of the form
`[label](path.md)` in simple, unindented top-level prose paragraphs. Labels
can contain Markdown punctuation escapes. Destinations can use balanced
parentheses, punctuation escapes, angle brackets for spaces, literal Unicode,
and UTF-8 percent encoding. A fragment is ignored when matching the note.
Raw `.` and `..` segments normalize within the Notebook. Use `%23` for a
literal hash in a filename. Paths compare exactly, including case and Unicode
spelling. Absolute and external URLs, query strings, root escapes, malformed
percent escapes, encoded separators or dot segments, and unsafe characters
are ineligible. Destinations never trigger filesystem reads.

The supported subset omits images, inline code, fenced and indented code,
escaped link examples, titles, reference links, nested labels, multiline
links, and HTML. The recognizer skips paragraphs with unsupported or ambiguous
syntax, including lists, quotes, headings, and paragraphs with indented lines.
A potential HTML block, ambiguous indented fence after a container, or invalid
backtick fence opener can end extraction for the rest of that note. This is a
bounded Markdown subset. Empty output covers only this subset.

The scan allows up to 16 MiB of traversed relative path bytes and Markdown
contents. Link destinations over 2,048 source bytes are outside the supported
subset. The command reports at most 50 backlink lines.

| Exit | Stdout | Meaning |
| --- | --- | --- |
| 0 | Rows or empty | Complete result for the subset. Empty results have a distinct diagnostic on stderr. |
| 1 | Empty | ID missing or duplicated, or scan incomplete. Details are on stderr. |
| 1 | First 50 rows | Truncation reported on stderr. |
| 2 | Empty | Invalid arguments, invalid ID, or unsafe root. |
| 4 | Empty | Root identity changed during inspection. |
| 5 | Empty where possible | Fatal filesystem or output error. |

### Try the experimental stable-link rename proof

Run this from the checkout with the pinned Rust tools and the existing offline
Cargo inputs. The two fixture notes use `.md.fixture` in the checkout so the
original `examples/` Notebook still lists its four notes.

```sh
(
  set -eu
  cargo build --locked --offline --bin rkn
  scratch=$(mktemp -d /private/tmp/rkn-stable-link.XXXXXX)
  trap 'rm -rf -- "$scratch"' EXIT
  fixture=examples/stable-link-rename
  cp "$fixture/Source.md.fixture" "$scratch/Source.md"
  cp "$fixture/Draft.md.fixture" "$scratch/Draft.md"
  cp "$fixture/experimental-link.txt" "$scratch/"
  target/debug/rkn experimental-stable-link "$scratch"
  mkdir "$scratch/Archive"
  mv "$scratch/Draft.md" "$scratch/Archive/Final decision.md"
  target/debug/rkn experimental-stable-link "$scratch"
  cmp "$fixture/Source.md.fixture" "$scratch/Source.md"
  cmp "$fixture/experimental-link.txt" "$scratch/experimental-link.txt"
)
```

The two invocations print these tab-separated rows.

```text
stable backlink	Source.md	5	Draft.md
repair preview	current	Draft.md
stable backlink	Source.md	5	Archive/Final decision.md
repair preview	Draft.md	Archive/Final%20decision.md
```

The source-owned fixture record pairs the source ID and its unique exact link
label with the target ID and last-known Notebook-relative path. Each invocation
reads the record and inspects note identities from disk, then checks the one
standalone link in the source using the existing Markdown subset. The source
continues to contain the ordinary link `[Atlas decision](Draft.md)`. After
the move, its destination is stale in an ordinary Markdown viewer. The
prototype reports the exact replacement destination for a human to review.

Use this command on a quiescent, disposable local Notebook. It needs no index,
reads only the target's identity header and has no write operation. Missing or
duplicate identities, incomplete identity inspection, a changed or ambiguous
anchor, a reused old path and unsafe targets produce an unavailable result.
The preview supports standalone links with plain labels and ASCII path
components that round-trip through the existing parser, including spaces
rendered as `%20`. Other cases are unavailable. The record is a fixture for
this experiment. `rkn backlinks` continues to match ordinary relative paths.

### Try collection-scoped resolution

Build `rkn` as above on macOS arm64 or 64-bit Linux x86-64 or arm64 with
`openat2` available, then run this from the checkout. Both fictional
collections contain a note with ID `n42`. The smoke test checks that removing
the Fen note leaves Fen resolution unavailable while Harbor still resolves.

```sh
(
  set -eu
  case "$(uname -s)" in
    Darwin) scratch=$(mktemp -d /private/tmp/rkn-collection.XXXXXX) ;;
    *) scratch=$(mktemp -d /tmp/rkn-collection.XXXXXX) ;;
  esac
  trap 'rm -rf -- "$scratch"' EXIT
  cp -R examples/collection-scoped-resolve/. "$scratch"
  mv "$scratch/fen/Field notes.md.fixture" "$scratch/fen/Field notes.md"
  mv "$scratch/harbor/Tide log.md.fixture" "$scratch/harbor/Tide log.md"
  target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" fen n42
  mv "$scratch/fen/Field notes.md" "$scratch/fen/Revised field notes.md"
  target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" fen n42
  rm -- "$scratch/fen/Revised field notes.md"
  if target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" fen n42 \
      >"$scratch/missing.out" 2>"$scratch/missing.err"; then
    exit 1
  fi
  test ! -s "$scratch/missing.out"
  grep -Fxq 'rkn: collection-scoped resolution unavailable: missing note ID' "$scratch/missing.err"
  target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" harbor n42
)
```

```text
Field notes.md
Revised field notes.md
Tide log.md
```

Use distinct, nonoverlapping absolute roots on a quiescent local filesystem.
Each `experimental-collection.txt` fixture holds a single ID of at most 128
ASCII letters, digits, underscores or hyphens, starting with a letter or digit
and ending with a newline. The resolver reads both identity records and scans
Markdown only in the selected root. Missing or ambiguous IDs and incomplete
or stale inspection leave stdout empty. Each invocation uses fresh disk state
and leaves the files in place.

On Linux, the resolver uses `openat2` to reject nested mounts, including
same-device bind mounts of directories and individual files. On macOS, it
compares each entry's device and opaque filesystem ID with its root and
rejects descendant directories flagged as mountpoints or mount triggers.
Both implementations check the identity records before reading them and
reject a directory matching the nonselected root's device and inode before
descending. Other targets report the command unavailable. These checks are
for quiescent local fixtures with stable mounts. macOS filesystem IDs can
match across aliases, and isolation from concurrent changes or mount
administrators is outside the experiment. Durable initialization,
cross-collection links and recovery also remain outside this Stage 1 and F1
experiment.

### Search a Notebook

Use `rkn search <notebook> <phrase>` to find a literal phrase in one Notebook.
Search the synthetic example and pass the returned path to `read`.

```sh
target/debug/rkn search "$notebook" 'Friday'
target/debug/rkn read "$notebook" 'Projects/Atlas/Meeting notes.md'
```

The search prints these tab-separated rows on stdout.

```text
Projects/Atlas/Meeting notes.md	7	…ill label both trays on Friday. Rowan will bring a measuring cup.
Projects/Atlas/種.md	3	Friday: tray labels are ready. The first measurements are due Monday.
```

Each row contains the exact Notebook-relative path, one-based line number, and
excerpt around the first match on that line. Supply one UTF-8 argument of 1 to
96 bytes with at least one non-whitespace character. Terminal controls, Unicode
line separators, and directional formatting controls are rejected in phrases.
Matching is case-sensitive, preserves spaces, and uses the original text without
Unicode normalization. Search checks all Markdown source, including frontmatter
and fenced code, regardless of note IDs. It accepts LF, CRLF, and an
unterminated final line. Each matching line contributes at most one row.

Search uses the same read-only inspection as `list` and keeps at most 50 matches
in UTF-8 byte order by path, then numeric line order. Excerpts include up to 24
rendered bytes before the match and fit within 160 UTF-8 bytes. `…` marks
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

### Rebuild and verify an external index

The index commands are available in the macOS arm64 developer preview. Use an
absolute index file path under an existing directory outside the Notebook. Both
path hierarchies must contain real directories on a trusted, stable local
filesystem.

```sh
cache_dir="$(mktemp -d "${TMPDIR:-/tmp}/rkn-index.XXXXXXXX")"
cache_dir="$(cd "$cache_dir" && pwd -P)"
target/debug/rkn index rebuild "$notebook" "$cache_dir/index.sqlite"
target/debug/rkn index verify "$notebook" "$cache_dir/index.sqlite"
```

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

### Search the last rebuild snapshot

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

Try the snapshot behavior on a disposable copy of the fictional example.

```sh
demo="$(mktemp -d "${TMPDIR:-/tmp}/rkn-search.XXXXXXXX")"
demo="$(cd "$demo" && pwd -P)"
cp -R examples "$demo/notebook"
notebook="$demo/notebook"
index_file="$demo/index.sqlite"
note="$notebook/Projects/Atlas/Meeting notes.md"
target/debug/rkn index rebuild "$notebook" "$index_file"
target/debug/rkn index search "$notebook" "$index_file" '種'
sed 's/Friday/Sunday/' "$note" > "$demo/edited.md"
mv "$demo/edited.md" "$note"
target/debug/rkn search "$notebook" 'Sunday'                         # finds the edit
target/debug/rkn index search "$notebook" "$index_file" 'Sunday'     # no matches
target/debug/rkn index rebuild "$notebook" "$index_file"
target/debug/rkn index search "$notebook" "$index_file" 'Sunday'     # finds the edit
```

#### Small timing comparison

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

### Read and edit safely

All commands assume a stable, trusted local directory. Path-based checks cannot
guarantee containment if another process deliberately replaces files or
directories during an operation. Filesystem reads may update access times.

Try a direct-child splice in a disposable Notebook.

```sh
# Run from the checkout using a disposable Notebook.
notebook=$(mktemp -d /private/tmp/rkn-example.XXXXXX)
printf 'hello\r\n' > "$notebook/note.md"
target/debug/rkn read "$notebook" note.md
# Send the seven original bytes, followed immediately by the replacement.
printf 'hello\r\nhi' | target/debug/rkn splice "$notebook" note.md 0 5 7
target/debug/rkn read "$notebook" note.md  # hi followed by the original CRLF
```

Offsets are half-open byte positions on UTF-8 boundaries. An identical edit
leaves the file in place. The `read` and `splice` exit codes are 0 for success,
2 for invalid input, 3 for Busy, 4 for Stale, 5 for an I/O error before commit, 6 for Unknown,
and 7 for committed with durability unconfirmed. After an uncertain outcome
or lost acknowledgement, reread the Markdown path before retrying. Reads leave
orphan temporary files alone.

Use disposable ordinary files on a filesystem with working directory locks
and directory sync. Give `rkn` exclusive editing access during the trial.
An outside editor can race the final rename.
Replacement changes the inode and can drop ACLs and extended attributes.
The process-kill checks cover complete old and new files, while actual
power-loss behavior depends on the filesystem and storage.

## Local development checks

Use Rust and Cargo 1.97.1 with their rustfmt and Clippy components. If you
manage an existing 1.97.1 toolchain with rustup and need those components, add
them with `rustup component add --toolchain 1.97.1 rustfmt clippy`. Make the
toolchain available on `PATH`. Install Just separately through your usual
package manager (for example, `brew install just` on macOS). The recipes were
verified with Just 1.59.0 and use Git, Bash, and awk.

Run from the checkout.

```sh
just --list
just preflight
just quality
```

`just quality` runs preflight, the format check, typechecking and strict
Clippy across all Cargo targets, the test suite, and the size advisory.
Run gates individually with `just fmt-check`, `just typecheck`, `just lint`,
or `just test`. Run `just fmt` when you want to apply formatting to source
files. Recipes use the installed tools and run Cargo offline, with the
lockfile enforced for typechecking, linting and tests. These checks are for
local Rust development and review.

### Optional SQLite rebuild proof

Run the four synthetic tests with an explicitly selected SQLite CLI that
supports FTS5 with the `unicode61` tokenizer. On macOS, use the system binary.

```sh
RKN_TEST_SQLITE=/usr/bin/sqlite3 \
  cargo test --locked --offline --lib index_proof -- --ignored
```

The tests rebuild from disposable Markdown fixtures and stage the database
beside the copied Notebook. They check publication after complete inspection,
external edits, deletions, renames and recovery of discarded index state.
`just quality` skips these tests and requires no SQLite executable. The
`rkn search` preview still scans Markdown directly.

The proof compares SQLite's case-sensitive `instr` scan with the literal
preview. FTS5 `MATCH` uses tokens. For example, `friday` matches the token
`Friday`, while the substring `rida` matches only in the literal scan.
[Prototype evidence](docs/roadmap/09-research-prototypes.md#rebuildable-sqlitefts5-proof)

### Review guidance

- Explain why the code takes an approach when a constraint, invariant or
  failure mode would be easy to miss. Let the code express the operation itself.
- Use `just size` to review cohesion from 400 lines and consider splitting
  or documenting why a file stays together from 650 lines. The advisory
  counts physical lines, including blanks and comments, in tracked Rust
  files under `src/`. It skips `tests.rs`, `*.generated.rs`, and files in
  `tests/`, `generated/`, or `fixtures/` directories.

## License

RuneKnowledge is licensed under the [Apache License, Version 2.0](LICENSE).
