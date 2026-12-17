# Reference projects and prototype decisions

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 09

Research rule. Build an independent application. Study successful workflows in existing products and measure our implementation against them. No upstream fork, feature-parity checklist or assumption that every pattern belongs in the product.

## v0.1 reference quality and prototype priorities

Obsidian and Notion are explicit experience benchmarks for smooth, familiar Markdown capture and review. Study live inline rendering, source mode, fast insertion, shortcuts, command menus, attachment paste/drop, split panes, tabs and autosave/undo. Benchmark the user workflow and responsiveness, then implement an independent UI. Do not treat their feature catalogs or proprietary storage representations as requirements.

Study handwriting-centric tools for both document-first and canvas-first workflows. Prototype the same note identity and shared content model in both presentations, including three collapse/preview/expand states and movable/resizable Markdown cards. Measure switches between views, preserved selection/anchor, stylus quality and replay of an earlier revision. Confirm SVG, Markdown, audio and transcript originals remain viewable outside RuneKnowledge even when enhanced views are unavailable.

Prototype order. Start Linux and macOS. Keep the renderer portable, then qualify Windows near the end of v0.1. Prioritize local SQLite indexing, source portability, local scoped privacy and CLI parity. PostgreSQL, mobile, semantic retrieval, meeting provider and Rune adapter trials remain future stage work unless a narrowly scoped feasibility experiment is needed. P4 must run with recognition disabled for v0.1. Treat v1.0 readiness as a flexible outcome informed by real pre-v1.0 use.

## Product language and visual direction

Naming decision. Use RuneKnowledge in product copy, documentation and the application title. The descriptor is “a local-first, connected knowledge workspace.” A Notebook is where someone writes and revisits related notes. A Workspace brings authorized collections together. Prefer familiar actions such as New note, Open Notebook and Switch Workspace.

Visual exploration. Test an open book whose spine joins several strokes into one mark, inspired by a bindrune. The separate strokes represent sources that remain identifiable when combined. Check legibility at app-icon size, in one color and in light and dark themes. Keep the visual metaphor out of permission and approval controls.

Optional vocabulary. Test Recall for retrieval, Forge for synthesis, Threads for relationships and Origins for provenance. Compare each with Search, Synthesize, Related notes and Sources. Use plain language wherever the branded term makes the action harder to predict. These are design candidates, with no feature or release commitment.

## What to study

Each row defines a comparison to run. These are research prompts. They do not certify a competing product’s behavior, license compatibility or performance.

| Reference set | Task to study | Evidence to collect |
| --- | --- | --- |
| Obsidian, Inline Ink, VS Code | Edit a mixed note, rename its target and reopen in an ordinary editor. | Count rewritten lines, broken references and steps to repair. |
| SilverBullet, Logseq, SiYuan, TriliumNext | Link to a block and list relevant decisions across a project. | Save a readable query. Measure how edits and moved blocks affect results. |
| Notion, Joplin, Anytype, Outline | Publish a draft from private notes into a team library. | Check inherited access, attachments, old links and what a second identity sees. |
| AFFiNE, Capacities, Tana | Present the same facts as a document, table and linked object. | Count duplicate data and inspect the export without the app. |
| Notability, Goodnotes, Xournal++, Rnote | Annotate during playback. Write small letters, erase and rotate. | Capture latency, lost strokes, accidental scrolls and audio alignment. |
| Zed, VS Code, Git | Open a large workspace and recover from concurrent changes. | Record time to edit, peak memory, conflict clarity and diff quality. |
| Hindsight, Repowise, GitHub | Find which clients, tests and docs a library change affects. | Score missing dependencies, unsupported claims and traceable source locations. |

## Reference flows to reproduce

Use Inline Ink’s SVG embeds and the Obsidian CLI as baselines for portable editing and automation. Run our test again with every graphical client closed. Keep a working collection readable in ordinary Markdown tools throughout.

Compare SilverBullet’s object index with our proposed note, block and task queries. Compare Joplin’s notebook sharing with our collection boundaries. Use Notability’s audio playback to evaluate whether selecting a sketch reaches the correct discussion. Record omissions and failure cases alongside useful patterns.

## Experiments that change a decision

### P1 Pen and text on the same surface

Build a short mixed note in Tauri with CodeMirror decorations and an active Canvas, then reverse the presentation into a full-page handwriting-first note with editable Markdown cards. On a representative pen-enabled Linux device, test palm contact, barrel controls, punctuation, split panes, position/size, collapse/preview/expand, rotation and an interrupted save. Test macOS desktop interaction early and repeat Windows qualification near the end of v0.1. Record device, driver, display refresh, OS, display server and WebView versions. A mouse trace cannot pass the pen fidelity test.

[Ink and pen controls](04-editor-ink-audio.md#ink-i1)

If a tested platform drops input or exceeds the [performance targets](08-delivery-verification.md#performance-budgets), isolate event delivery from rendering and storage. Compare a native drawing surface and a minimal Rust UI using GPUI or Slint before considering a full UI change. Require evidence that text selection, IME, accessibility and ordinary Markdown editing survive the change.

### P2 Choose one mobile client

Implement the same thin slice in Flutter with a Rust bridge and Tauri Mobile. On Android and iOS, open a fixture offline, edit text, play audio, draw where supported, suspend, resume and recover. Compare frame times, memory, battery use, selection, keyboard behavior, bridge traffic, packaging and code duplication. Favor Flutter if it meaningfully improves the capture experience or reliability enough to justify owning another UI. Choose one implementation after both trials.

[Mobile alternatives](01-architecture.md#mobile-and-web)

### P3 Storage and privacy

For v0.1, load the synthetic corpus into SQLite and verify identity, ordering, permissions and traversal limits. Measure query plans at 100,000 notes. Run the local private-link test with separate scoped identities and roots, including inspection of outbound data. Compare SQLite and PostgreSQL when the optional service is implemented.

[Storage and query design](05-search-relationships.md#storage-decisions)

#### Rebuildable SQLite/FTS5 proof

Verified four opt-in tests on macOS 26.6.2 (arm64) with Rust 1.97.1 and
`/usr/bin/sqlite3` 3.51.0. The tests reuse the four Markdown examples from
`dcee35d` and the CLI's synthetic literal search fixture.
[Reproduction command](../manual-tests/search.md#optional-sqlite-rebuild-proof)

Each test starts in a private scratch directory. The proof uses the existing
Notebook traversal and builds a fresh sibling database in one transaction.
It checks SQLite and FTS5 integrity, compares stored rows with inspected
Markdown, rechecks the source, and publishes the closed database with a
same-directory rename. The tests verify logical equality after a clean rebuild,
reconciliation after edit, delete and rename, and preservation of the
previous generation after incomplete inspection or a superseded snapshot.
They also recover from a missing, truncated or corrupt database and an
unfinished shadow transaction. Markdown remains authoritative.

The literal comparison uses `instr` and checks path, line, excerpt, order and
the 50-result cap. FTS5 `MATCH` with `unicode61` agrees on the example token
`Friday` and differs on case, substrings and punctuation. Index rows use
generation-local path and line locators. The rename test also verifies
experimental ID resolution directly from Markdown.

The explicit test executable keeps the proof offline and avoids adding a Cargo
dependency. A mock would leave SQLite persistence and FTS5 behavior untested.
Compare a system-linked Rust driver with bundled SQLite when selecting a
production driver, including licensing, platform feature coverage, offline
build inputs and binary size. Concurrent updates, crash durability, supported
platform qualification, full Stage 1, Q1 and v0.1 retrieval acceptance remain
open. [Index lifecycle](05-search-relationships.md#index-lifecycle)

#### External index commands on macOS arm64

The developer preview uses rusqlite 0.41.0 with bundled SQLite 3.54.1 and
FTS5. The offline Cargo lock pins an 11-crate closure. On macOS 26.6.2 arm64
with Rust 1.97.1 and Apple Clang 21.0.0, equivalent locked release builds
weighed 560,880 bytes at baseline and 2,506,064 bytes with the commands.
The feature build links SQLite statically and lists only libSystem as a
dynamic dependency.

A synthetic workload with 1,200 notes, 153,600 lines and 11,706,720 bytes of
Markdown produced a 41,631,744-byte image. Peak RSS was 225,738,752 bytes
for rebuild and 131,645,440 bytes for read-only verification. Both commands
compare an exact-byte manifest, and verification checks the stored FTS rows
and inverted index. Qualification covered rejected foreign and malformed
images, observed races, no-clobber publication and process kills before and
after rename. The index remains separate from literal search. Linux and
power-loss qualification remain open. [Command contract](../cli/search.md#rebuild-and-verify-an-external-index)

### P4 Original files and recognition

Round-trip unfamiliar front matter, ordinary Markdown, third-party SVG and a corrected transcript through a fresh checkout. For v0.1, run handwriting and audio review with recognition disabled, including both note presentations. Evaluate configured recognition services separately after the MVP. Preserve failed samples with permission. Use fictional content in published fixtures.

[Portable round trip](02-portability-recovery.md#export-and-migration)

Notebook trial. Ask a first-time user to open a Markdown folder as a Notebook, find it from a second Workspace and explain who can see a new note. Rename the folder outside the application and repeat the exercise. Record accidental copies, stale links and any mistaken assumptions about sharing. Revise the mapping or labels if users cannot predict the destination and audience.

### P5 Meeting automation

Use a test organizer and an excluded attendee. Replay duplicate and late events against a synthetic recurring series. Prove meeting separation, permission checks and preservation of corrections before enabling any real import. Recheck current provider terms, artifact permissions and event delivery requirements at implementation time.

[Connector alternatives](07-meeting-sources.md#provider-adapters-m1)

## Optional interoperability prototype

Use fixtures before coupling releases. Read a versioned RuneContext decision and a RuneCode run from a local test directory. Display the source, status and revision in RuneKnowledge. Change the revision, withdraw a grant and remove the adapter. Record any stale claim, unauthorized result or dependency on companion software. Use [R1 and R2](08-delivery-verification.md#optional-integration-verification) before expanding the integration.

[Companion exchange contract](06-agents-extensions.md#optional-exchange-with-runecontext-and-runecode)

## Dependency and decision record

For each proposed dependency, record its purpose, license, transitive graph, enabled features, supported targets, maintainer activity, security history, binary and cold-start deltas, replacement cost and removal procedure. Prefer a maintained parser, text editor, codec or cryptographic library when it satisfies these checks. Document exceptions and disable unused capabilities.

Record each decision with a stable ID, status, alternatives evaluated against the same fixture, exact build and hardware, result files, tradeoffs, selected option and a trigger for reconsideration. A failed prototype is useful evidence. Do not promote a proposal into a requirement without updating the [decision register](00-product-scope.md#decision-register) and the [verification case](08-delivery-verification.md#acceptance-register).

## Related contracts

- [Decision register](00-product-scope.md#decision-register)
- [Performance targets](08-delivery-verification.md#performance-budgets)
- [Acceptance register](08-delivery-verification.md#acceptance-register)
