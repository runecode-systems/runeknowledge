# Notebook inspection and editing

Follow the [manual test setup](README.md). See the
[Notebook contract](../cli/notebook.md) for accepted paths and exit codes.

## List and read the example Notebook

Check that `list` prints four paths in byte order and `read` returns the
original bytes of the nested note.

```sh
(
  set -eu
  notebook="$(pwd -P)/examples"
  listing=$(target/debug/rkn list "$notebook")
  test "$listing" = 'Inbox.md
Projects/Atlas/Decisions.md
Projects/Atlas/Meeting notes.md
Projects/Atlas/種.md'
  target/debug/rkn read "$notebook" 'Projects/Atlas/Meeting notes.md' |
    cmp "$notebook/Projects/Atlas/Meeting notes.md" -
)
```

## Splice a disposable note

Send the seven original bytes followed immediately by the replacement. The
first edit keeps the original CRLF. A second attempt using the old base must
return stale (4) and preserve the new bytes.

```sh
(
  set -eu
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/rkn-splice.XXXXXXXX")
  scratch=$(cd "$scratch" && pwd -P)
  trap 'rm -rf -- "$scratch"' EXIT
  mkdir "$scratch/notebook"
  notebook="$scratch/notebook"
  printf 'hello\r\n' > "$notebook/note.md"
  target/debug/rkn read "$notebook" note.md > "$scratch/read.out"
  cmp "$notebook/note.md" "$scratch/read.out"
  printf 'hello\r\nhi' | target/debug/rkn splice "$notebook" note.md 0 5 7
  printf 'hi\r\n' > "$scratch/expected"
  target/debug/rkn read "$notebook" note.md > "$scratch/read.out"
  cmp "$scratch/expected" "$scratch/read.out"
  status=0
  printf 'hello\r\nhi' | target/debug/rkn splice "$notebook" note.md 0 5 7 || status=$?
  test "$status" -eq 4
  cmp "$scratch/expected" "$notebook/note.md"
)
```
