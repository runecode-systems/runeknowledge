# Portable files, identity and recovery

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 02

Portability test. On a machine that has never run this application, open a private checkout of a fictional collection with an ordinary editor and image viewer. Read the text, inspect the original ink revisions, play the recording, follow relative links and find the corrected transcript. Rebuilding indexes must recover the same explicit relationships.

## v0.1 portability and local history commitments

Portability is a release gate. Use conventional UTF-8 Markdown for text and accepted transcripts, self-contained standard SVG for rendered ink with documented optional edit metadata, original standard audio and other imported media, and VTT/SRT where available. Store layout, topics, IDs and relationships in versioned documented metadata. Use standard relative links whenever possible. Rich cross-collection relationships may require a RuneKnowledge resolver, but ordinary readers must still see the readable label and original files. Never hide the only readable copy in application data.

Persist Markdown-first and handwriting-first notes through the same files and revision scheme. Keep Markdown stably anchored and human-readable, including readable references to ink and audio and a fallback reading order for spatial cards. Canvas geometry is presentation metadata in document coordinates. Opening a source in a different presentation mode or changing preview size cannot fork the content or overwrite the original ink.

Local history. Record meaningful committed revisions for note text, ink, source/transcript corrections and relation changes, with stable IDs, revision metadata and authorship. Provide a history view with text comparison, old asset previews and an explicit restore action that commits a new revision while retaining the current one. Coalesce ordinary typing autosaves into useful history points. Keep the retention policy documented and distinguish index rebuild from removal of historical content.

Recovery and migration. The journal protects acknowledged saves and recoverable drafts at each write boundary. Expose actionable state for interrupted saves and external conflicts. Export an authorized collection or Workspace with original files, manifest, relationships and retained revision history, excluding caches, credentials and forbidden data. Restore on a clean machine, verify digests and links and rebuild the SQLite indexes from files. Git is an optional user-controlled storage/backup route. Automated backup scheduling and sync are later candidates.

Desktop Markdown checkpoints remain private while normal manual Save writes the
canonical note. Checkpoint publication is disabled on Linux and macOS. The
available exchange operations can displace a directory that replaces the note
after validation. The recovery fixture models preserved versions for inspection.
An uncertain publication pauses checkpoint operations for the affected note and
preserves evidence for review.

At-rest encryption. v0.1 uses ordinary filesystem access controls and source-owned collection boundaries. The app does not claim to protect plaintext from other processes with OS-level access. Optional application-managed encryption and key custody are post-v1.0 exploration if users need them. Such an option must preserve an authorized export and recovery path.

## Authoritative data

| Information | Durable representation | Recovery rule |
| --- | --- | --- |
| Typed content and accepted transcripts | UTF-8 Markdown, ordinary links and explicit metadata | Preserve unknown fields, formatting and user corrections. |
| Editable ink | Self-contained SVG with rendered vector strokes and optional bounded editing data | Each commit has a distinct file. Unknown metadata permits static viewing. |
| Audio, video, images and imported documents | Original bytes plus a Markdown reference, or an authorized provider reference | Preserve original bytes when permitted. Explain unavailable references. |
| Identities and typed links | Portable IDs, explicit anchors and versioned relationship records | Restore without relying on file paths alone. |
| Collaboration | Server membership, access policy, durable change history and revision manifests | Back up with source files. A checkout alone cannot restore server permissions. |
| Derived results | Local SQLite or shared database indexes, previews, embeddings | Discard and rebuild from authorized records. Exclude caches from sync. |

A document’s accepted text, original media and imported evidence have different roles. A transcript cannot replace the recording or SVG. If retention policy removes the recording, retain only permitted derivative records and display source availability accurately. See [meeting-source retention](07-meeting-sources.md#retention-and-revocation).

## Notebook portability

Proposed mapping. A Notebook can open at a collection root or a folder within it. An existing Markdown directory can serve as the first Notebook without a conversion step. Keep titles, links and attachments usable with ordinary tools. A Workspace records which collections a user can open. Rebuilding that view must leave the underlying notes intact.

Rename example. Rename Design Reviews to API Reviews inside the same collection. Retain note IDs, revision history and source references. Repair affected relative links only where authorized. If an external move is ambiguous, show the unresolved reference and offer repair. Moving content across collections follows the [reviewed publishing rules](03-workspaces-privacy-sync.md#publishing-private-work).

## Proposed portable format v1

The following paths, field names and URI scheme are design proposals. Freeze a version only after a clean-checkout test, an external-edit test and an export to a second Markdown reader. Use synthetic shortened IDs in fixtures and collision-resistant opaque IDs in production.

| Relative path | Meaning |
| --- | --- |
| `Notes/Review.md` | Primary note. Ordinary Markdown remains useful without the application. |
| `Notes/Architecture.md` | Same-collection destination with stable note ID. |
| `Ink/b7/r1.svg` and `Ink/b7/r2.svg` | Two complete committed revisions of block b7. |
| `Transcripts/b7-r2.md` | Reviewed text whose source is precisely revision r2. |
| `Audio/a4/recording.m4a` | Retained original audio. Link time ranges separately. |
| `.workspace/collection.json` | Portable schema version, collection ID and conventions. Never store credentials here. |
| `.workspace/relations/…` | Optional source-owned relationship records for richer semantics or external targets. |

### Example note on disk

```markdown
---
id: n42
type: meeting
---
# API review
![State diagram](../Ink/b7/r2.svg)
[Corrected text](../Transcripts/b7-r2.md)
[Architecture](Architecture.md)
[Discussion at 12m08s](../Audio/a4/recording.m4a#t=728)
```

Readers without media fragment support can open the file and seek using the visible label. Keep titles and captions meaningful outside the app. Do not encode the only readable content in a cache or opaque metadata.

## Identity and link resolution

A collection is the root of identity, permissions and sync. A note ID survives a rename within it. Give independently referenced blocks explicit portable anchors. Use an immutable revision ID for a specific source and a digest to verify bytes. An unpinned link follows the current revision. A citation that names evidence stays pinned even when a newer revision exists.

Keep ordinary relative links inside a collection. The picker and handwritten gesture may accept double-bracket input and emit a portable link. For links requiring resilience, keep a source-owned record pairing the source anchor with target IDs and the last known path. Resolve against the ID first. Repair stale paths only after validating that the expected anchor and target remain intact.

An example of the proposed cross-collection form is `[API design](knowledge://c2/n8#b3)`. Save it exclusively with the source. Resolve through an authorized mount. A missing mount, revoked grant or ambiguous identity produces an unavailable target. Never fall back to title matching, silently redirect or copy private paths into shared files. Ordinary readers keep the label. Cross-collection navigation requires a resolver.

A typed relation records source collection, note, optional block and revision, kind, target IDs and optional evidence range. Record provenance and review state where applicable. Removing an explicit link invalidates its derived edge. Quarantine a detached relationship record for reconciliation instead of recreating removed text.

External ownership. For an authorized link to a RuneContext specification or RuneCode result, retain the originating product, stable record identity and exact revision with the local reference. Resolve the current revision separately. A cached excerpt remains a copy subject to source policy. Never replace the original citation when the upstream record changes.

## Existing Markdown and external edits

Open an unmanaged directory in inspection mode without rewriting it. Index legacy files by path until an explicit operation needs durable identity. Offer a preview before adding IDs in bulk. Preserve front matter, comments, line endings, whitespace, code fences and unknown extensions outside the edited span. Skip unsafe paths and report unreadable files individually.

For duplicate IDs after a copy, report both paths, block ambiguous writes and offer a new ID for the copy. Preserve the original ID on a verified move. For a changed block anchor, show both revisions and let the writer reattach. An old cache must never decide which duplicated file is authoritative.

## Commit and recovery protocol

1. **Bind.** Capture operation ID, collection, note, block, expected note revision, anchor fingerprint, base asset revision and content digest. Validate destination access and path containment. Lock the collection’s short commit section and recheck identity. Durable journals are device-local and must survive ordinary index deletion.
2. **Stage immutable content.** Write new asset bytes to a temporary file on the destination filesystem, flush and validate, then publish under a unique revision name without overwriting an existing file. Persist the journal transition. Keep a complete recovery copy even if the note update fails.
3. **Attach conditionally.** Re-read the target and check its expected revision and anchor. Patch only the intended bytes. Write and flush a replacement, retain prior recoverable content and atomically replace where the filesystem supports it. Sync directory metadata where available. Never infer atomicity across multiple files.
4. **Confirm and reconcile.** Verify the written reference and digest, complete the journal, then schedule indexing, sync and optional recognition. On restart, compare the recorded operation and current files. Complete only unambiguous work. Keep unattached revisions visible in recovery with preview, destination and explicit attach or export actions.

| Fault injection | Required observation |
| --- | --- |
| Cancel before commit | Last committed assets and note remain byte-identical. Discard only that draft. |
| Disk full or interruption during staging | No broken new reference. Report unsaved data and preserve usable drafts. |
| Note moved, deleted or externally edited | Keep the new asset recoverable. Prompt for a verified destination. Do not write another note. |
| Crash after reference update | Replay discovers a matching revision. No duplicate attachment or job effect. |
| Two offline writers on the same ink base | Preserve both branches, identify the displayed revision and offer reconciliation. |
| Note arrives before asset or transcript | Show a pending attachment. Retry on arrival without removing the link or invoking OCR. |

An external editor may ignore cooperative locks. Detect divergent bytes before and after replacement and preserve known versions. Qualify each filesystem’s replace and recovery behavior. Do not promise transactional isolation across unmanaged editors.

## Export and migration

Export a selected collection with all allowed artifacts, referenced transcripts, retained versions, manifests and checksums. Preview excluded assets, unresolvable cross-collection links and policy limits. Exclude secrets, caches, temporary images, queues and local UI state. Restore into an empty directory and verify hashes and link destinations before activating sync.

Open unsupported newer schemas read-only. Version migrations must support dry run, a verified backup, a resumable journal and restoration of the earlier format. Preserve unknown fields. Reindex after migration. See the [sync protocol](03-workspaces-privacy-sync.md#proposed-server-protocol) for tombstones and [recovery verification](08-delivery-verification.md#release-and-recovery) for destructive tests.

## Related contracts

- [Reviewed publishing](03-workspaces-privacy-sync.md#publishing-private-work)
- [Tombstones](03-workspaces-privacy-sync.md#proposed-server-protocol)
- [SVG interoperability](04-editor-ink-audio.md#svg-interoperability)
- [Source retention](07-meeting-sources.md#retention-and-revocation)
- [Recovery exercises](08-delivery-verification.md#release-and-recovery)
