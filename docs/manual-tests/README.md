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

## Opt-in desktop Markdown publication checks

Run on macOS or Linux with pinned Rust and Cargo 1.97.1, cached offline
dependencies, and a temporary directory on a local filesystem supporting
native exchange, birth times and directory sync.

```sh
cargo test --locked --offline --lib desktop_save::drafts::publication::tests:: -- --ignored --list
cargo test --locked --offline --lib desktop_save::drafts::publication::tests:: -- --ignored --test-threads=1
```

The tests use fictional notes and the same Rust writer intended for desktop
autosave. They kill the worker before exchange, after exchange before directory
sync, and after sync before acknowledgement. They cover binary and same-byte
external replacements in the syscall gap, successive saves, late writes through
an old descriptor, malformed receipts, stale targets and exhausted capacity.
Cold inspection repeats against the same inventory, including exact bytes and
inode identities.

The writer needs an exact private checkpoint and same-filesystem evidence
storage. Its write-once receipts and slots share the private draft directory.
Existing evidence consumes capacity, and publication stops when the 64-operation
or 16 MiB publication budget is exhausted. Late writes by external holders can
grow retained files. Unsupported exchange and cross-device storage fail without
a fallback.

Inspection classifies visible layouts without replay or cleanup. A killed worker
cannot report whether directory sync finished. Process termination does not
verify power-loss durability.
