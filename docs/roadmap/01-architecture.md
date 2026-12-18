# Rust engine and client architecture

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 01

Architecture decision. The headless RuneKnowledge Rust library owns collection semantics. A desktop app, CLI and later mobile app call the library directly. An optional Rust service coordinates shared collections. A personal user can create, edit, search, recover and export a workspace with no account, server, license check or AI provider.

## v0.1 architecture and platform order

Release boundary. Linux and macOS are the initial development and test environments. Keep Rust operations, file contracts and common Vue/TypeScript UI portable. Add and qualify Windows packaging, WebView behavior and supported input near the end of v0.1 implementation. Mobile, shared service, HTTP and MCP are later candidates and do not gate the standalone release.

One note, two presentation modes. Model a note as an ordered collection of content blocks with stable identities, source revisions and typed references. Markdown remains canonical for text and ordinary navigation. A handwriting-first view uses the same ink assets and Markdown blocks, with optional documented spatial positions and dimensions. Use durable layout metadata and a readable fallback order. Do not introduce a second note storage or commit path, or require arbitrary canvas-to-text layout conversion. View mode is presentation state.

Keep the text editor, pen surface, card placement and playback controls as view-specific interactions. Reuse domain validation, registration, storage, history, save/recovery, links, search and export operations. Switch ink and audio among collapsed indicator, inline preview and full-page views using the same note, block, anchor, revision and portable original. An explicit control must remain available even where pen input or a gesture is unsupported.

Editor quality. Prioritize responsive live inline Markdown rendering with raw source mode, slash commands, command palette and shortcuts, attachment paste and drop, multiple tabs and split panes, undo/redo and clear autosave. Protect composition input, selection and scroll when opening or collapsing a media block. Profile pen and text interactions on Linux/macOS first and qualify Windows late. Measure whether users can switch presentations and return to the same selection, scroll position and focus.

## Workspace and Notebook in the client

Workspace navigation. Resolve each mounted collection for the current identity. Show which Notebook is open, where a new note will be written and who can read it. In personal mode, open the local Notebook directly. Keep navigation preferences separate from the portable files.

Write destination. Resolve the Notebook to a collection and location before starting a draft. Retain the original destination through pane changes, background recording and retries. If the destination disappears or access changes, preserve any permitted local draft and request a new choice. Never fall back to another mounted collection.

## Execution boundaries

Treat the following as module responsibilities. Start in a single Rust workspace. Split crates only where dependency isolation, platform support or independent testing warrants it.

| Module | Owns | Boundary |
| --- | --- | --- |
| Domain and policy | Identities, access, references, revisions, validation | Pure inputs and decisions. No database calls from views. |
| Workspace and files | Mounts, paths, source bytes, write journal and recovery | Only this layer commits files. Preserve unknown data. |
| Parsing and indexing | Markdown spans, metadata, text, edges, artifact associations | Consume committed revisions. Drop obsolete work. |
| Queries | Typed filters, access checks, bounded traversal, cursors | One logical plan. Separate SQLite and PostgreSQL implementations. |
| Capture and jobs | Ink commits, media manifests, recognition drafts, imports | Input rendering stays in the client. Process committed sources asynchronously. |
| Sync and service | Change feed, conflicts, permissions, history, object transfer | One active sync writer per working copy. Recheck grants at commit. |
| Adapters | Tauri commands, CLI, mobile bridge, later HTTP and MCP | Translate validated requests. Preserve the same error and revision semantics. |

## Local mutation path

A client opens a collection and requests a note with its identity and revision. Draft text, selection, scroll and active strokes stay in the editor. Submit a bounded edit with an expected revision and operation ID to the engine. The engine resolves the originating collection, rechecks authorization and applies the [durable commit protocol](02-portability-recovery.md#commit-and-recovery-protocol).

Return the committed revision as soon as the authoritative write succeeds. Publish a scoped change event. The index worker updates the changed document and dependent references in one local transaction. Queue sync and optional processing independently. A slow indexer must never hold the editor’s write lock.

A read that depends on the new index can request a minimum revision or receive a pending status. Opening the saved file immediately must show the committed content. A crash before indexing is recoverable by replay or reconciliation. A crash before a durable save cannot produce a success response.

## Concurrent tools

The CLI must work when the desktop is closed. With both running, use a per-collection writer lease or OS lock for short commits and a transactionally claimed job queue. Recheck file identity and content after acquiring the lock. File watchers are hints. Reconcile on resume, overflow and explicit repair. Avoid treating our own notifications as new external edits.

## Optional connections to other Rune products

Keep the local engine independent of RuneContext and RuneCode. For a later integration, begin with a versioned file exchange or structured CLI call. Keep adapters outside the editor and storage core. Share examples and compatibility tests across repositories while each product controls its own data, implementation language and release schedule.

Opening a Notebook, rebuilding the index and exporting personal work must succeed with both integrations absent. If a project source goes offline, show its availability and last verified revision where permitted. Exclude unverified content from claims about the current project state.

## Desktop client

Baseline. Tauri 2, Vue 3, strict TypeScript, Vite, native CSS and a small design-token set.

First make opening and reading an existing Notebook understandable offline. Then qualify one shared Rust save before expanding into the full editor. Bind the save to its originating destination, expected revision and full original bytes. Reject stale writes, preserve bytes outside the edit and reread canonical Markdown before retrying an uncertain outcome.

Before 1.0, add an appearance picker with System as the default and several built-in presets across light and dark variants. If time permits, add a design-your-own palette using the same semantic color roles. Provide a preview and a reset to a built-in preset. Check text, controls and focus indicators for contrast, preserve state cues beyond color, and retain a legible preset if a custom palette fails those checks.

For the full editor, prototype CodeMirror 6 as the editor foundation. Use editor decorations and widgets to replace visible embeds with interactive surfaces while the underlying document stays readable as text. Keep a source view, keyboard-accessible command palette, folder tree, recent notes, split panes, search, backlinks and a clear save indicator.

Give each pane a separate view identity. Tie pending writes to collection, note, block, source revision and anchor. Switching focus, dragging a tab or closing a pane cannot redirect a pending save. Mark a dirty tab before closing. Offer resume, save or discard for recoverable drafts.

Render only visible blocks and list rows. Coalesce pointer samples on the drawing surface and render ink in the current frame. Transfer finalized strokes or bounded batches to Rust. Avoid per-sample IPC, copying entire recordings through JSON and reparsing a whole collection after each keystroke. Stream media and use cancellable, paged queries.

## Portability and accessibility

Test keyboard-only editing, screen reader labels, high contrast, large text, copy and paste, bidirectional text, grapheme-safe deletion, composition input and touch selection. An embedded block needs an accessible caption, open action and keyboard exit. A gesture must have a visible alternative.

Tauri uses platform WebViews. Treat Fedora with WebKitGTK, Windows with WebView2 and macOS with WKWebView as distinct test environments. Instrument input delivery, layout, frame submission, disk and index waits separately. Profile a failing path before replacing a framework. Keep ScriptC outside the baseline. Revisit native UI or a specialized renderer only after the [pen and text trials](09-research-prototypes.md#p1-pen-and-text-on-the-same-surface).

## Mobile and web

Android and iOS are product targets. Flutter with a Rust FFI bridge is the leading candidate. Compare it with Tauri Mobile before committing to a second UI. Keep handles opaque, validate lengths and ownership, cancel work on disposal and isolate blocking I/O. The Rust API must expose coarse operations usable from either runtime.

First mobile capability is opening a clean copy, rendering Markdown and SVG, following authorized links, searching approved text and playing available recordings offline. Add editing, recording and pen support by tested device capability. Persist interrupted capture before suspension where possible and disclose incomplete data on resume.

A future self-hosted web client can use the authenticated service over a private network. Keep credentials and database connections off the browser. A browser session must not inherit access to every local mount on the host. Full web editing, offline browser parity and public hosting remain deferred.

## Deployments and operations

| Mode | Components | Failure behavior |
| --- | --- | --- |
| Personal offline | Local files, Rust library and SQLite | All core operations available with network disabled. |
| Personal sync | One selected file sync adapter or private Git remote | Local commits survive an unreachable remote. Show queued changes. |
| Self-hosted team | Rust service, PostgreSQL, protected file or object storage | Use an authorized local replica when policy permits. Pause transfers on auth failure. |
| Organization | Team stack plus identity integration, roles, policy, audit and backups | Fail closed for unknown membership. Restore permissions before reopening access. |

A managed service is a later distribution option. Do not require it for self-hosting. Distinguish durable access and history records from disposable indexes. Monitor queue depth, age of last successful sync, index lag, failed jobs, local disk pressure and save latency without logging note bodies, queries, recordings or tokens.

Exit test. Prepare one collection in the CLI, edit it in two desktop panes, kill the indexer and reopen with the CLI. Verify source readability, correct save target and a successful rebuild. Then disconnect the optional service and repeat the local steps. See the [acceptance register](08-delivery-verification.md#acceptance-register) for evidence requirements.

## Related contracts

- [Portable commits](02-portability-recovery.md#commit-and-recovery-protocol)
- [Effective access](03-workspaces-privacy-sync.md#proposed-baseline-roles)
- [Editing](04-editor-ink-audio.md#editing-markdown)
- [Indexing](05-search-relationships.md#index-lifecycle)
- [CLI schema](06-agents-extensions.md#proposed-cli-schema-v1--product-v01-g1)
