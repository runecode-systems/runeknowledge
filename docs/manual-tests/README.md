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

## Desktop Markdown publication and recovery checks

Production checkpoint publication returns unsupported on Linux and macOS before
it creates evidence or changes Markdown. Private checkpoints and read-only
inspection remain available. The editor still uses normal manual Save.

Run the fixture tests with pinned Rust and Cargo 1.97.1, cached offline
dependencies, and a temporary directory on a local filesystem supporting birth
times and directory sync.

```sh
cargo test --locked --offline --lib desktop_save::drafts::publication::tests:: -- --include-ignored --test-threads=1 --nocapture
```

The tests model a file exchange through a test-only sequence in disposable
fixtures. They kill the worker before the sequence, after it and before the
directory sync, and after sync and before acknowledgement. The sequence does
not establish a safe or atomic production writer, and process termination
does not verify power-loss durability. Case and Unicode alias checks depend
on the fixture volume. Linux ACL checks use `setfacl` when available, and
UID mismatch checks require root. GID mismatch checks require root or an
alternate group. Record the prerequisite messages alongside the harness totals.
Treat each `SKIP` as unrun coverage even when the harness reports the enclosing
test as passed. Use a case-insensitive volume for the rename cases and a
case-sensitive volume for the distinct-entry controls.

Recovery evidence and private checkpoints share an app-local store. Recovery
lookups require exact on-disk spelling below the Notebook root. Inspection reads
a bounded scope header before reading any receipt payload or retained Markdown.
Unscoped damage is reported separately.

The reader fixtures check for exact staged bytes before exchange and exact
displaced bytes after exchange and in verified history. Wrong-note requests,
binary replacements, identical bytes on replacement inodes, late writes, and
missing or out-of-range operations yield no retained bytes. A broken link
prevents reads of affected predecessors while newer verified bytes remain
readable. Successful and rejected reads preserve the fixture's paths, bytes,
and inodes without replay or cleanup.

Within one Notebook, ambiguous evidence preserves both versions and pauses the
affected note's checkpoint inspection, updates, shutdown pinning, and discard.
A second note can still checkpoint, inspect, pin, and discard its own draft in
the shared store, including after reopening it.

The desktop manual Save guard checks scoped evidence while holding the store,
Notebook and note parent locks. Fixture coverage for the guard and comparison
reader does not qualify production publication. The final replacement step
needs a primitive that atomically rejects a substituted directory, symlink,
special file, hard link or alias at the exchange boundary. An exchange that can
displace any of those targets remains disqualified even with preflight checks
and attempted rollback. Manual Save retains its existing final check/rename
race against noncooperating external writers.

Record synthetic recovery, real native publication, desktop interoperability,
and power-loss durability separately. Real native publication and power-loss
qualification are open. See [desktop draft recovery](desktop-draft-recovery.md)
for the desktop checklist.
