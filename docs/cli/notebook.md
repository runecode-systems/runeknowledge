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

## Read one note as JSON

Use the opt-in form `rkn read ROOT PATH.md --json`. It uses the same
Notebook and Markdown checks as plain read. JSON mode requires a UTF-8
requested path, including for direct-child notes.

With working stdout, the command emits one UTF-8 JSON object followed by a
newline. On exit 0 the response has this shape.

~~~json
{"schema":1,"ok":true,"path":"Projects/Atlas/Meeting notes.md","content":"# Meeting notes\n"}
~~~

The example content is illustrative. The decoded `content` encodes back to
the exact bytes returned by plain read, including BOMs, line endings and any
final newline. The `path` echoes the requested Notebook-relative path.
This single-note G1 slice omits revision tokens, identity and source
attribution. The echoed path carries no guarantee of stable identity or
freshness after the read.

A missing note, for example, produces this response.

~~~json
{"schema":1,"ok":false,"error":{"code":"unavailable"}}
~~~

| Exit | Error code | Meaning |
| --- | --- | --- |
| 2 | `invalid_input` | Invalid path or content, or unsafe root or target |
| 3 | `unavailable` | Notebook busy |
| 4 | `stale` | The engine detected a changed path or snapshot |
| 5 | `unavailable` | Root or note missing, or permission denied |
| 5 | `io_error` | Other read I/O failure |

Read failures use fixed codes and leave stderr empty. A stdout failure
exits 5 with a fixed stderr diagnostic. In that case stdout may be
incomplete. Invocations outside the documented argument forms use the
ordinary CLI usage error.
