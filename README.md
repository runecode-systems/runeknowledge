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
directory and supports byte-range edits to direct Markdown children. The full
v0.1 headless CLI is planned.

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
