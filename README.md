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
checkout. It reads and edits one existing UTF-8 Markdown file directly inside
an absolute Notebook directory. The full v0.1 headless CLI is planned.

Build with `cargo build --offline --bin rkn` using Rust 1.97.1.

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
leaves the file in place. Exit codes are 0 for success, 2 for invalid input,
3 for Busy, 4 for Stale, 5 for an I/O error before commit, 6 for Unknown,
and 7 for committed with durability unconfirmed. After an uncertain outcome
or lost acknowledgement, reread the Markdown path before retrying. Reads leave
orphan temporary files alone.

Use disposable ordinary files in a stable, trusted local directory with
working directory locks and directory sync. Give `rkn` exclusive editing
access during the trial. An outside editor can race the final rename.
Replacement changes the inode and can drop ACLs and extended attributes.
The process-kill checks cover complete old and new files, while actual
power-loss behavior depends on the filesystem and storage.
