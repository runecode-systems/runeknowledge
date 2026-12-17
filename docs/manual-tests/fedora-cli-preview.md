# Fedora CLI preview smoke check

Fedora verification is pending. Run this from the v0.0.1 source checkout on
Fedora with Rust and Cargo 1.97.1 on `PATH`, the locked Cargo inputs available
offline, and the local linker available. Use Bash for the command block.

The block builds `rkn`, checks the version and sorted listing, compares the
returned note byte for byte, and checks a live search hit. The commands read
the fictional Notebook in `examples/` and leave its files untouched. SQLite
index commands are available on macOS arm64 only.

```bash
(
  set -euo pipefail
  cat /etc/fedora-release
  uname -m
  rustc --version
  cargo --version
  cargo build --locked --offline --bin rkn

  rkn=target/debug/rkn
  notebook="$(pwd -P)/examples"
  note='Projects/Atlas/Meeting notes.md'

  version=$("$rkn" --version)
  test "$version" = 'rkn 0.0.1'
  listing=$("$rkn" list "$notebook")
  test "$listing" = 'Inbox.md
Projects/Atlas/Decisions.md
Projects/Atlas/Meeting notes.md
Projects/Atlas/種.md'
  "$rkn" read "$notebook" "$note" | cmp "$notebook/$note" -
  results=$("$rkn" search "$notebook" 'Friday')
  grep -Fq -- "$(printf '%s\t7\t' "$note")" <<< "$results"
)
```
