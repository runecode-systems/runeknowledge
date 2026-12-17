# Search and index checks

Follow the [manual test setup](README.md). See the
[search and index contracts](../cli/search.md) for phrase rules, limits, and
exit codes.

## Search a Notebook

Search for `Friday` in the fictional Notebook, then read the first matching
note. The expected rows use `printf` to produce literal tabs.

```sh
(
  set -eu
  notebook="$(pwd -P)/examples"
  expected=$(printf '%s\t%s\t%s\n' \
    'Projects/Atlas/Meeting notes.md' 7 '…ill label both trays on Friday. Rowan will bring a measuring cup.' \
    'Projects/Atlas/種.md' 3 'Friday: tray labels are ready. The first measurements are due Monday.')
  results=$(target/debug/rkn search "$notebook" 'Friday')
  test "$results" = "$expected"
  target/debug/rkn read "$notebook" 'Projects/Atlas/Meeting notes.md'
)
```

## Rebuild, verify, and search a snapshot

Run on macOS arm64. Rebuild and verify an index beside a disposable Notebook
copy. Check that live search sees an outside edit immediately, verification
reports a stale snapshot, and indexed search sees the edit after a rebuild.

```sh
(
  set -eu
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/rkn-search.XXXXXXXX")
  scratch=$(cd "$scratch" && pwd -P)
  trap 'rm -rf -- "$scratch"' EXIT
  cp -R examples "$scratch/notebook"
  notebook="$scratch/notebook"
  index_file="$scratch/index.sqlite"
  note="$notebook/Projects/Atlas/Meeting notes.md"

  rebuilt=$(target/debug/rkn index rebuild "$notebook" "$index_file")
  test "$rebuilt" = rebuilt
  freshness=$(target/debug/rkn index verify "$notebook" "$index_file")
  test "$freshness" = current
  target/debug/rkn index search "$notebook" "$index_file" '種' > "$scratch/indexed"
  grep -Fq "$(printf 'Projects/Atlas/種.md\t4\t')" "$scratch/indexed"

  sed 's/Friday/Sunday/' "$note" > "$scratch/edited.md"
  mv "$scratch/edited.md" "$note"
  target/debug/rkn search "$notebook" 'Sunday' > "$scratch/live"
  grep -Fq "$(printf 'Projects/Atlas/Meeting notes.md\t7\t')" "$scratch/live"
  status=0
  target/debug/rkn index verify "$notebook" "$index_file" > "$scratch/freshness" || status=$?
  test "$status" -eq 4
  grep -Fxq stale "$scratch/freshness"

  target/debug/rkn index search "$notebook" "$index_file" 'Sunday' > "$scratch/indexed" 2> "$scratch/search.err"
  test ! -s "$scratch/indexed"
  grep -Fxq 'rkn: no matches' "$scratch/search.err"
  target/debug/rkn index rebuild "$notebook" "$index_file" > "$scratch/rebuild"
  grep -Fxq rebuilt "$scratch/rebuild"
  target/debug/rkn index search "$notebook" "$index_file" 'Sunday' > "$scratch/indexed"
  grep -Fq "$(printf 'Projects/Atlas/Meeting notes.md\t7\t')" "$scratch/indexed"
)
```

## Optional SQLite rebuild proof

Run the four synthetic tests with an explicitly selected SQLite CLI that
supports FTS5 with the `unicode61` tokenizer. On macOS, use the system binary.

```sh
RKN_TEST_SQLITE=/usr/bin/sqlite3 \
  cargo test --locked --offline --lib index_proof -- --ignored
```

The tests rebuild from disposable Markdown fixtures and stage the database
beside the copied Notebook. They check publication after complete inspection,
external edits, deletions, renames, and recovery of discarded index state.
`just quality` skips these tests and requires no SQLite executable.

The proof compares SQLite's case-sensitive `instr` scan with the literal
preview. FTS5 `MATCH` uses tokens. For example, `friday` matches the token
`Friday`, while the substring `rida` matches only in the literal scan.
[Prototype evidence](../roadmap/09-research-prototypes.md#rebuildable-sqlitefts5-proof)
