# Fresh-copy Notebook portability smoke test

Run from the repository root in a POSIX shell on macOS or Linux. Use the
[local prerequisites](../../CONTRIBUTING.md#local-prerequisites) with Rust and
Cargo 1.97.1 and the locked dependencies already available offline. The shell
uses standard utilities, including `mktemp`, `cmp`, `diff`, `find`, and `od`.
The index steps run on macOS arm64, where the
[external index commands](../cli/search.md#rebuild-and-verify-an-external-index)
are available. Linux runs the plain-file, identity, backlink, and live search
checks.

```sh
cargo build --locked --offline --bin rkn
```

The [fictional Notebook](../../examples/portable-notebook/) contains two
Markdown templates, a self-contained SVG, and a PCM WAV. The procedure
materializes `.md` names in scratch, then copies only those four files to a
second location. It builds each index from scratch beside its Notebook.

```sh
(
  set -eu
  repo=$(pwd -P)
  rkn="$repo/target/debug/rkn"
  fixture="$repo/examples/portable-notebook"
  scratch=$(mktemp -d "${TMPDIR:-/tmp}/rkn-portable.XXXXXXXX")
  trap 'rm -rf -- "$scratch"' EXIT
  scratch=$(cd "$scratch" && pwd -P)
  original="$scratch/original/Notebook"
  fresh="$scratch/fresh/Notebook"
  mkdir -p "$original/media" "$original/notes" "$fresh/media" "$fresh/notes"

  cp "$fixture/Signal.md.fixture" "$original/Signal.md"
  cp "$fixture/notes/Lookout.md.fixture" "$original/notes/Lookout.md"
  cp "$fixture/media/lookout.svg" "$original/media/lookout.svg"
  cp "$fixture/media/signal.wav" "$original/media/signal.wav"

  printf '%s\t%s\t%s\n' Signal.md 6 '0.00–0.25 s: low tone' > "$scratch/expected-hit"
  check_index() {
    case "$(uname -s):$(uname -m)" in
      Darwin:arm64)
        notebook=$1
        index=$2
        test ! -e "$index"
        rebuilt=$("$rkn" index rebuild "$notebook" "$index")
        test "$rebuilt" = rebuilt
        verified=$("$rkn" index verify "$notebook" "$index")
        test "$verified" = current
        "$rkn" index search "$notebook" "$index" 'low tone' > "$3"
        cmp "$scratch/expected-hit" "$3"
        ;;
    esac
  }

  check_notebook() {
    notebook=$1
    listing=$("$rkn" list "$notebook")
    test "$listing" = 'Signal.md
notes/Lookout.md'
    for relative in Signal.md notes/Lookout.md; do
      cmp "$fixture/$relative.fixture" "$notebook/$relative"
      "$rkn" read "$notebook" "$relative" > "$scratch/read"
      cmp "$notebook/$relative" "$scratch/read"
    done
    cmp "$fixture/media/lookout.svg" "$notebook/media/lookout.svg"
    cmp "$fixture/media/signal.wav" "$notebook/media/signal.wav"

    grep -Fxq '[Signal transcription](../Signal.md)' "$notebook/notes/Lookout.md"
    grep -Fxq '![Lookout sketch](../media/lookout.svg)' "$notebook/notes/Lookout.md"
    grep -Fxq '[Signal recording](../media/signal.wav)' "$notebook/notes/Lookout.md"
    grep -Fxq '[Source recording](media/signal.wav)' "$notebook/Signal.md"
    test -f "$notebook/notes/../Signal.md"
    test -f "$notebook/notes/../media/lookout.svg"
    test -f "$notebook/notes/../media/signal.wav"

    grep -Fq '<svg xmlns="http://www.w3.org/2000/svg"' "$notebook/media/lookout.svg"
    grep -Fq '<title>Lantern on a hilltop lookout</title>' "$notebook/media/lookout.svg"
    wav_header=$(od -An -tx1 -N 44 "$notebook/media/signal.wav" | tr -d '[:space:]')
    test "$wav_header" = 52494646042f000057415645666d74201000000001000100401f0000803e00000200100064617461e02e0000
    test "$(wc -c < "$notebook/media/signal.wav" | tr -d '[:space:]')" -eq 12044

    lookout=$("$rkn" resolve "$notebook" lookout-note)
    test "$lookout" = 'notes/Lookout.md'
    signal=$("$rkn" resolve "$notebook" lookout-signal)
    test "$signal" = 'Signal.md'
    backlinks=$("$rkn" backlinks "$notebook" lookout-signal)
    test "$backlinks" = "$(printf 'notes/Lookout.md\t8')"
    "$rkn" search "$notebook" 'low tone' > "$scratch/live"
    cmp "$scratch/expected-hit" "$scratch/live"
  }

  check_notebook "$original"
  check_index "$original" "$scratch/original/index.sqlite" "$scratch/original.hit"

  for relative in Signal.md notes/Lookout.md media/lookout.svg media/signal.wav; do
    cp "$original/$relative" "$fresh/$relative"
  done

  check_index "$fresh" "$scratch/fresh/index.sqlite" "$scratch/fresh.hit"
  check_notebook "$fresh"
  if [ -f "$scratch/original.hit" ]; then
    cmp "$scratch/original.hit" "$scratch/fresh.hit"
  fi
  diff -r "$original" "$fresh"
  for notebook in "$original" "$fresh"; do
    test "$(cd "$notebook" && find . -print | LC_ALL=C sort)" = '.
./Signal.md
./media
./media/lookout.svg
./media/signal.wav
./notes
./notes/Lookout.md'
  done
  examples=$("$rkn" list "$repo/examples")
  test "$examples" = 'Inbox.md
Projects/Atlas/Decisions.md
Projects/Atlas/Meeting notes.md
Projects/Atlas/種.md
stylus-prototype/README.md'

  if [ "${RKN_PORTABLE_MEDIA_CHECK:-0}" = 1 ]; then
    printf 'Open the copied Notebook in plain tools at %s\n' "$fresh"
    printf 'Press Enter after checking the Markdown, SVG, and WAV.\n'
    read -r answer
  fi
  printf 'Portable Notebook smoke check passed.\n'
)
```

Expect byte-identical Markdown and media, both IDs resolving to the same
relative paths, and one backlink at `notes/Lookout.md` line 8. The narrow
phrase `low tone` yields one row from `Signal.md` line 6. On macOS arm64,
both rebuilds report `rebuilt`, both verifications report `current`, and
both indexes return that exact row. This phrase is a literal match and a
whole-token match. The Notebook trees contain only the four intended files
and their directories. Listing the repository examples still gives five
notes.

For the plain-tool check, set `RKN_PORTABLE_MEDIA_CHECK=1` in the shell
before running the block. At the pause, open `notes/Lookout.md` in an ordinary
Markdown viewer or text editor and follow its relative destinations in the
printed copy. The SVG shows a lantern on a hill. An ordinary WAV player
should play a low tone, a brief pause, and a higher tone over 0.75 seconds.
`Signal.md` records those three intervals. Press Enter to clean up the
scratch directories and unset `RKN_PORTABLE_MEDIA_CHECK` when finished.

## Mixed-note recovery acceptance fixture

```sh
cargo test --locked --offline --test cli portable_notebook::portable_notebook_fresh_copy -- --exact
```

The fixture publishes and explicitly saves a first editable SVG alongside
the existing Markdown links, original WAV, and transcript. It publishes a
different editable SVG, then replaces the note with a byte-identical file
before attempting to save the new reference. Expect a stale-save error, the
first reference and asset to remain intact, and the second SVG to remain
readable while unattached. A fresh capture explicitly saves the second
reference. After a same-directory rename, the fixture copies the expected
files, verifies exact Markdown and media bytes and both SVGs, checks ID
resolution, backlinks, and live transcript search, and rebuilds an external
index on macOS arm64.

The same-byte replacement simulates a stale attachment at the boundary
between two file operations. Coverage is limited to those file operations
and the fresh-copy read path. Power-loss durability, multi-file atomicity,
and complete revision history require separate verification.
