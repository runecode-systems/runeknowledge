# Collection-scoped resolution

Follow the [manual test setup](README.md). The command is available on macOS
arm64 and 64-bit Linux x86-64 or arm64 with `openat2`. See the
[collection contract](../cli/links.md#collection-scoped-resolution) for root
and filesystem requirements.

Both [fictional collections](../../examples/collection-scoped-resolve/) have
a note with ID `n42`. Check that Fen resolves before and after a rename.
Removing its note must produce exit 1 and empty stdout while Harbor still
resolves. The three successful results should be `Field notes.md`,
`Revised field notes.md`, and `Tide log.md`, each followed by a newline.

```sh
(
  set -eu
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/rkn-collection.XXXXXXXX")
  scratch=$(cd "$scratch" && pwd -P)
  trap 'rm -rf -- "$scratch"' EXIT
  cp -R examples/collection-scoped-resolve/. "$scratch"
  mv "$scratch/fen/Field notes.md.fixture" "$scratch/fen/Field notes.md"
  mv "$scratch/harbor/Tide log.md.fixture" "$scratch/harbor/Tide log.md"

  target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" fen n42 > "$scratch/actual"
  printf '%s\n' 'Field notes.md' > "$scratch/expected"
  cmp "$scratch/expected" "$scratch/actual"

  mv "$scratch/fen/Field notes.md" "$scratch/fen/Revised field notes.md"
  target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" fen n42 > "$scratch/actual"
  printf '%s\n' 'Revised field notes.md' > "$scratch/expected"
  cmp "$scratch/expected" "$scratch/actual"

  rm -- "$scratch/fen/Revised field notes.md"
  status=0
  target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" fen n42 \
    > "$scratch/missing.out" 2> "$scratch/missing.err" || status=$?
  test "$status" -eq 1
  test ! -s "$scratch/missing.out"
  grep -Fxq 'rkn: collection-scoped resolution unavailable: missing note ID' "$scratch/missing.err"

  target/debug/rkn experimental-resolve "$scratch/fen" "$scratch/harbor" harbor n42 > "$scratch/actual"
  printf '%s\n' 'Tide log.md' > "$scratch/expected"
  cmp "$scratch/expected" "$scratch/actual"
)
```
