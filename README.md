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
directory, resolves experimental note IDs within that directory, and supports
byte-range edits to direct Markdown children. The full v0.1 headless CLI is
planned.

Build with `cargo build --offline --locked --bin rkn` using Rust 1.97.1.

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

### Review guidance

- Explain why the code takes an approach when a constraint, invariant or
  failure mode would be easy to miss. Let the code express the operation itself.
- Use `just size` to review cohesion from 400 lines and consider splitting
  or documenting why a file stays together from 650 lines. The advisory
  counts physical lines, including blanks and comments, in tracked Rust
  files under `src/`. It skips `tests.rs`, `*.generated.rs`, and files in
  `tests/`, `generated/`, or `fixtures/` directories.
