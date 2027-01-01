# Note IDs and links

See [build instructions](../../README.md#experimental-cli-from-source),
[link checks](../manual-tests/links.md), and
[collection checks](../manual-tests/collection-resolution.md).

## Resolve a note ID

Use `rkn resolve ROOT NOTE_ID` to find the current path of a note after a
rename within the selected Notebook. Follow the
[Notebook root requirements](notebook.md).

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

## Inspect relative Markdown backlinks

`rkn backlinks ROOT NOTE_ID` inspects one Notebook read-only. It first requires
a complete scan and a unique ID under the same frontmatter rules as `resolve`.
It then finds supported links whose relative path resolves to that note's
current scanned path. Moving a target leaves its old links unresolved until
their source paths are edited. The command derives results from live notes on
each run.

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

Use `rkn backlinks ROOT NOTE_ID --json` for the
[structured retrieval response](search.md#structured-retrieval).

## Preview a stable link repair

Run `rkn experimental-stable-link ROOT` with the
[stable-link fixture](../../examples/stable-link-rename/). Its
`experimental-link.txt` record stores the source ID, the unique exact link label,
the target ID, and the last-known Notebook-relative target path, in that order
with one field per line. The IDs must be distinct and follow the
[note ID rules](#resolve-a-note-id).

Each invocation reads the record and inspects note identities from disk, then
checks the one standalone link in the source using the existing Markdown
subset. The source continues to contain the ordinary link
`[Atlas decision](Draft.md)`. After the move, its destination is stale in an
ordinary Markdown viewer. The prototype reports the exact replacement
destination for a human to review.

Use this read-only command on a quiescent, disposable local Notebook. It needs
no index and reads only the target's identity header. Missing or
duplicate identities, incomplete identity inspection, a changed or ambiguous
anchor, a reused old path and unsafe targets produce an unavailable result.
The preview supports standalone links with plain labels and ASCII path
components that round-trip through the existing parser, including spaces
rendered as `%20`. Other cases are unavailable.
`rkn backlinks` continues to match ordinary relative paths.

The command prints two tab-separated rows on success (exit 0). The stable
backlink row gives the source path, one-based line number, and current target
path. The repair preview row gives `current` or the old link
destination, followed by the proposed destination relative to the source.
Unavailable results print a diagnostic on stderr with empty stdout and exit 1.
Invalid command syntax exits 2. A filesystem or output error while emitting
results can exit 5.

The record is limited to 4,096 bytes. Inspection is limited to 16 MiB across
traversed path bytes, identity inspection, and the source snapshot.

## Collection-scoped resolution

`rkn experimental-resolve ROOT_A ROOT_B COLLECTION_ID NOTE_ID` is available on
macOS arm64 and 64-bit Linux x86-64 or arm64 with `openat2` available. Both
roots must contain valid records with distinct collection IDs. Results never
fall back to the other collection. The selected root uses the same
[frontmatter and note ID rules](#resolve-a-note-id) as `resolve`.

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

| Exit | Meaning |
| --- | --- |
| 0 | Complete selected inspection with one match. Stdout contains its Notebook-relative path followed by a newline. |
| 1 | Missing or duplicate note ID, or incomplete inspection |
| 2 | Invalid arguments, missing or invalid identity record, unknown or duplicate collection ID, unsafe root or filesystem boundary, or unsupported target |
| 4 | Stale snapshot or changed path |
| 5 | Filesystem inspection or output error |

Unavailable results give a reason on stderr without printing candidate paths.
