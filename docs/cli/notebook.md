# Notebook commands

See [build instructions](../../README.md#experimental-cli-from-source) and
[manual checks](../manual-tests/notebook.md).

Use an absolute Notebook root made up of real directories. All commands assume
a stable, trusted local directory. Path-based checks cannot guarantee containment
if another process deliberately replaces files or directories during an operation.
Filesystem reads may update access times.

## List notes

`rkn list ROOT` and `rkn read ROOT PATH.md` leave the Notebook contents and
entries in place.

`list` validates the contents of each `.md` file and prints root-relative
paths in UTF-8 byte order, one per line. It skips regular files with other
extensions. Symlinks, special files, hard-linked Markdown,
unreadable entries, invalid Markdown encoding, and names with invalid UTF-8,
control characters or backslashes produce diagnostics on stderr.

| `list` exit code | Meaning |
| --- | --- |
| 0 | Complete inspection, including an empty Notebook |
| 1 | Partial inspection. Stdout contains the valid paths found and stderr describes skipped entries. |
| 2 | Invalid arguments or unsafe root |
| 4 | Root identity changed during inspection |
| 5 | Fatal filesystem or output error |

## Read and splice

`rkn read ROOT PATH.md` returns the exact UTF-8 bytes of an existing note.
Use a Notebook-relative path and quote paths with spaces. Reads leave orphan
temporary files alone.

`rkn splice ROOT NAME.md START END BASE_LEN` edits an existing direct-child
Markdown file. Send the full original contents on stdin, exactly `BASE_LEN`
bytes, followed immediately by the UTF-8 replacement through EOF. Offsets are
half-open byte positions on UTF-8 boundaries. The full base must still match
the file, including bytes outside the edit range. A successful splice produces
no stdout and preserves bytes outside that range. An identical edit leaves the
file in place.

For direct-child notes, `read` and `splice` accept exact filenames containing
control characters or non-UTF-8 bytes where the filesystem supports them.

| Exit | Meaning |
| --- | --- |
| 0 | Success |
| 2 | Invalid input |
| 3 | Busy |
| 4 | Stale |
| 5 | I/O error before commit |
| 6 | Unknown |
| 7 | Committed with durability unconfirmed |

After an uncertain outcome or lost acknowledgement, reread the Markdown path
before retrying.

Use disposable ordinary files on a filesystem with working directory locks
and directory sync. Give `rkn` exclusive editing access during the trial.
An outside editor can race the final rename.
Replacement changes the inode and can drop ACLs and extended attributes.
The process-kill checks cover complete old and new files, while actual
power-loss behavior depends on the filesystem and storage.
