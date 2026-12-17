# Single-note interruption recovery

Run the opt-in Rust proof from the repository root with the pinned tools and
offline inputs.

```sh
cargo test --locked --offline --lib tests::single_note_recovery:: -- --ignored --nocapture
```

Each case copies the fictional Harbor collection's direct-child Tide log
(`n42`) into fresh scratch. The tests print the scratch paths and leave their
evidence in place. The proof reserves an empty staging file under the existing
directory lock, then creates a single versioned 0600 operation record beside the
Notebook. It syncs the record and its parent before staging the body append.
The record binds the explicit operation ID, collection, note, root and path to
the original and staged file identities and the exact Markdown before and after.

The suite kills a worker before and after rename, simulates lost acknowledgement,
and injects stale edits, moves, identity mismatches and storage exhaustion.
Reopening compares the record with canonical Markdown without writing to either.

- **Applied** means the intended bytes and staged identity are visible at the bound path.
- **Pending** means the original bytes and identity are still visible there.
- **Conflict** means the observed destination, identity or bytes have diverged.
- **Unavailable** covers missing or malformed records and observations that cannot complete.

This is partial [F2 recovery](../roadmap/08-delivery-verification.md#acceptance-register).
Applied describes the observed state after reopen. Power loss, physical disk
exhaustion and cross-filesystem durability remain outside this proof. Recovery
ends at classification. Replay, evidence cleanup, asset history and production
journaling remain outside its scope.
