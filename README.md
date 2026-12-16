# runeknowledge
`rk` reads and edits one existing UTF-8 Markdown file directly inside an
absolute Notebook directory. Build with `cargo build --offline` using Rust 1.97.1.

```sh
# Run from the checkout using a disposable Notebook.
notebook=$(mktemp -d /private/tmp/rk-example.XXXXXX)
printf 'hello\r\n' > "$notebook/note.md"
target/debug/rk read "$notebook" note.md
# Send the seven original bytes, followed immediately by the replacement.
printf 'hello\r\nhi' | target/debug/rk splice "$notebook" note.md 0 5 7
target/debug/rk read "$notebook" note.md  # hi followed by the original CRLF
```

Offsets are half-open byte positions on UTF-8 boundaries. An identical edit
leaves the file in place. Exit codes are 0 for success, 2 for invalid input,
3 for Busy, 4 for Stale, 5 for an I/O error before commit, 6 for Unknown,
and 7 for committed with durability unconfirmed. After an uncertain outcome
or lost acknowledgement, reread the Markdown path before retrying. Reads leave
orphan temporary files alone.

Use disposable ordinary files in a stable, trusted local directory with
working directory locks and directory sync. Give `rk` exclusive editing
access during the trial. An outside editor can race the final rename.
Replacement changes the inode and can drop ACLs and extended attributes.
The process-kill checks cover complete old and new files, while actual
power-loss behavior depends on the filesystem and storage.
