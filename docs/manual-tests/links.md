# Note IDs and links

Follow the [manual test setup](README.md). See the
[ID and link contracts](../cli/links.md) for syntax and limits.

## Resolve an ID and find relative backlinks

Check that `n42` resolves to the meeting note and that the decisions note
links to it on line 5. The backlink row uses a literal tab.

```sh
(
  set -eu
  notebook="$(pwd -P)/examples"
  resolved=$(target/debug/rkn resolve "$notebook" n42)
  test "$resolved" = 'Projects/Atlas/Meeting notes.md'
  backlinks=$(target/debug/rkn backlinks "$notebook" n42)
  test "$backlinks" = "$(printf 'Projects/Atlas/Decisions.md\t5')"
)
```

## Try the experimental stable-link rename proof

The two [fixture notes](../../examples/stable-link-rename/) use `.md.fixture`
in the checkout so the original Notebook still lists four notes. The expected
rows below use shell `printf` to produce literal tabs and newlines. After the
rename, the preview proposes a new destination and leaves the source and
record byte-for-byte intact.

```sh
(
  set -eu
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/rkn-stable-link.XXXXXXXX")
  scratch=$(cd "$scratch" && pwd -P)
  trap 'rm -rf -- "$scratch"' EXIT
  fixture=examples/stable-link-rename
  cp "$fixture/Source.md.fixture" "$scratch/Source.md"
  cp "$fixture/Draft.md.fixture" "$scratch/Draft.md"
  cp "$fixture/experimental-link.txt" "$scratch/"

  target/debug/rkn experimental-stable-link "$scratch" > "$scratch/actual"
  printf '%s\t%s\t%s\t%s\n' 'stable backlink' Source.md 5 Draft.md > "$scratch/expected"
  printf '%s\t%s\t%s\n' 'repair preview' current Draft.md >> "$scratch/expected"
  cmp "$scratch/expected" "$scratch/actual"

  mkdir "$scratch/Archive"
  mv "$scratch/Draft.md" "$scratch/Archive/Final decision.md"
  target/debug/rkn experimental-stable-link "$scratch" > "$scratch/actual"
  printf '%s\t%s\t%s\t%s\n' 'stable backlink' Source.md 5 'Archive/Final decision.md' > "$scratch/expected"
  printf '%s\t%s\t%s\n' 'repair preview' Draft.md 'Archive/Final%20decision.md' >> "$scratch/expected"
  cmp "$scratch/expected" "$scratch/actual"
  cmp "$fixture/Source.md.fixture" "$scratch/Source.md"
  cmp "$fixture/experimental-link.txt" "$scratch/experimental-link.txt"
)
```
