# Manual tests

From the repository root, build with the [local prerequisites](../../CONTRIBUTING.md#local-prerequisites).

```sh
cargo build --locked --offline --bin rkn
```

Run each shell block from the repository root. The checks use fictional
[repo fixtures](../../examples/) and create disposable directories for notes
or caches they change. The single-note recovery proof retains its scratch
evidence. The other checks clean up when they exit.

- [Notebook inspection and byte-range editing](notebook.md)
- [Fedora source build and read-only CLI smoke check](fedora-cli-preview.md)
- [Desktop Notebook smoke check on macOS and Fedora](desktop-notebook.md)
- [Desktop Ink and Fedora GTK pen buttons](insert-sketch.md)
- [Desktop draft recovery and storage privacy](desktop-draft-recovery.md)
- [Note ID lookup, relative backlinks, and stable-link rename](links.md)
- [Fresh-copy Notebook portability](portable-notebook.md)
- [Collection-scoped resolution](collection-resolution.md)
- [Single-note interruption recovery (partial F2)](single-note-recovery.md)
- [Live search, index snapshots, and the optional SQLite proof](search.md)

See [CLI usage](../cli/README.md) for output contracts, exit codes, and
platform limitations.
