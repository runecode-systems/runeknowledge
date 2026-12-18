# Delivery plan and verification

[Roadmap](overview.md) · [Product scope](00-product-scope.md)

**Design v0.3** · Specification chapter 08

Status. Design v0.3 fixes the product v0.1 release boundary. Build sequence and performance targets remain subject to verification. No product tests or measurements are claimed. A fast benchmark never compensates for lost edits, a write to the wrong note or disclosure across collections.

## v0.1 release gate and living roadmap

Product v0.1 is the locked standalone MVP defined in [product scope](00-product-scope.md#locked-mvp-scope--product-v01). Execute feasibility, foundation, desktop and multimodal stages, followed by Windows port qualification near the end. Develop and test first on Linux and macOS. Keep implementations portable and confirm Windows install, editing, file interoperability, search, CLI, capture and supported input behavior before v0.1 completion. A synthetic local two-identity fixture tests privacy before any production server exists.

Stage 0–3 exit is necessary but not sufficient. The following local checks qualify the complete locked release. Preserve evidence with build, fixture, environment, measured result and repeatable procedure. The existing acceptance register remains applicable at the appropriate implementation stage. Future provider, recognition, collaboration, mobile, MCP and integration cases do not gate v0.1.

### V01-1 Desktop and organization

Install on Linux and macOS first and Windows late. With network disabled and no account/model, create two Workspaces, multiple Notebooks and nested folders. Switch between tabs, panes and Workspaces during capture. Verify original destination, no duplicates and correct scope. Run N1–N3.

[Desktop architecture](01-architecture.md#v01-architecture-and-platform-order) · [Workspace organization](03-workspaces-privacy-sync.md#v01-workspace-organization-and-privacy) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### V01-2 Editor

Exercise live rendered/source Markdown, slash commands and keyboard shortcuts, clipboard and drag-and-drop attachments, tabs, split panes, autosave and undo/redo. Confirm standard Markdown round trip and accessible controls. Profile responsive editing, scrolling and saving while indexing/capture runs. Run E1 and applicable performance cases.

[Scope contract](04-editor-ink-audio.md#editing-markdown) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### V01-3 Ink

Write in a Markdown-first note and switch between collapsed indicator, preview and full-page edit, then collapse all and reopen. Create a handwriting-first note, embed Markdown, position/resize its card and use all three states. Reopen, compare history and restore an earlier vector revision. Verify shared content identity, no duplicate save path, no lost strokes and readable fallback outside the app. Run I1 and explicit I2. Qualify optional gesture independently.

[Scope contract](04-editor-ink-audio.md#v01-multimodal-editing-experience) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### V01-4 Audio and transcripts

Record and import audio at a precise anchor in each note mode, pause, resume, play, seek, interrupt and recover. Import standalone transcript originals with and without cues. Link to the transcript/passage and a verified interval, tag/group notes, ink, audio and transcripts, suggest existing tags offline and confirm manual override. Missing cue times or media show honest unavailable state. Run A1 plus manual import/relationship cases.

[Scope contract](04-editor-ink-audio.md#audio-and-synchronized-notes-a1) · [Manual transcript import](07-meeting-sources.md#v01-manual-source-ingestion) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### V01-5 Retrieval

Search inside a Notebook, across a Workspace and across all authorized Workspaces using title, Markdown, transcript, tags/topics and metadata filters. Follow links to notes, blocks, ink and verified times. Traverse typed relations and navigate backlinks. Rename destinations, rebuild the SQLite index and compare desktop to CLI with stable identifiers, scope, snippets and bounded traversal. Run local Q1–Q2. Defer shared-store parity and semantic Q3.

[Scope contract](05-search-relationships.md#v01-search-topics-and-connected-knowledge) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### V01-6 Privacy

Compare two separate scoped identities, independent private roots and shareable-designated content before and after a private link and shared rename. Verify that the peer view reveals no private title, path, content, backlink, count, preview, tag, search result, export or CLI output. Verify no unapproved outgoing private payload. Run local S1 privacy checks. Production team sync and revocation are later.

[Scope contract](03-workspaces-privacy-sync.md#one-way-links) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### V01-7 Portability, history and recovery

Compare and restore meaningful text, SVG and source revisions without losing the prior state. Fault each write boundary and recover an interrupted draft. Verify that the engine rejects wrong-destination and stale writes. Export an authorized collection or Workspace with history and sources, restore in a clean directory on a second system, verify files using ordinary tools and rebuild indexes. Run F1–F2 and N3. Application-managed at-rest encryption remains a [post-v1.0 candidate](overview.md#beyond-v10).

[Scope contract](02-portability-recovery.md#v01-portability-and-local-history-commitments) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### V01-8 CLI

With desktop closed and network disabled, exercise versioned JSON search/read/query/backlinks, source citations, create/edit drafts and submit proposals against explicitly scoped current revisions. Confirm stable structured output, matching desktop results, author attribution, rejected stale/forged approval and idempotent replay. A private agent cannot leak into a team scope. Run G1 and the local G2 policy tests. Adapters are later.

[Scope contract](06-agents-extensions.md#v01-headless-agent-interface) · [Acceptance register](08-delivery-verification.md#acceptance-register)

### v0.2 onward and v1.0 readiness

Gather real-world pre-v1.0 usage feedback, fix defects, improve usability and prioritize the [candidate list](00-product-scope.md#what-ships-together). v1.0 is the readiness threshold for a stable, well-rounded product suitable for full daily community use. The candidate roadmap remains changeable. Additions or deferrals do not retroactively change the locked v0.1 scope. Optional at-rest encryption is post-v1.0 exploration.

## Delivery sequence

| Stage | Advancement evidence |
| --- | --- |
| [Stage 0 · Feasibility](#stage-0-feasibility) | Applicable P1–P5 |
| [Stage 1 · Foundation](#stage-1-foundation) | F1, F2, local Q1, G1 and rebuild |
| [Stage 2 · Desktop](#stage-2-desktop) | E1 and performance baselines |
| [Stage 3 · Multimodal MVP](#stage-3-multimodal-mvp) | Local V01-1–8 and Windows qualification |
| [Stage 4 · Collaboration](#stage-4-collaboration) | S1, S2, shared Q1–Q2 and server restore |
| [Stage 5 · Mobile](#stage-5-mobile) | D1, device input and offline grants |
| [Stage 6 · Assisted retrieval](#stage-6-assisted-retrieval) | I3, Q3, full G2 and M1–M2 as enabled |
| [Stage 7 · Extensions and web](#stage-7-extensions-and-web) | X1 and browser security review |

### Stage 0 Feasibility

- **Deliverable** · Pen and editor spike, two-user local privacy slice, file recovery and local query trials. Later mobile/provider trials are independent.
- **Advancement evidence** · Record P1–P5 in the prototype guide as applicable. Resolve storage and privacy risks before freezing interfaces.

[Prototype experiments](09-research-prototypes.md#experiments-that-change-a-decision) · [Write recovery](02-portability-recovery.md#commit-and-recovery-protocol) · [Local privacy](03-workspaces-privacy-sync.md#v01-workspace-organization-and-privacy)

### Stage 1 Foundation

- **Deliverable** · Collection identity, portable files, Rust engine, local index, headless CLI and revision checks.
- **Advancement evidence** · Pass F1, F2, Q1 local and G1 with the GUI closed. Demonstrate a full rebuild.

[Engine boundaries](01-architecture.md#execution-boundaries) · [Portable identity](02-portability-recovery.md#identity-and-link-resolution) · [Index lifecycle](05-search-relationships.md#index-lifecycle) · [CLI schema](06-agents-extensions.md#proposed-cli-schema-v1--product-v01-g1)

Local groundwork includes external index rebuild and verification (#10),
opt-in indexed search (#11), and read-only relative-path backlinks (#12).
The single-Notebook stable-link experiment adds a fresh-process rename
check from a portable fixture record and previews the exact relative repair.
On the worktree based at `a29a8e9`, the scratch reproduction and nine CLI
tests passed on macOS 26.6.2 arm64 with Rust 1.97.1. They cover unchanged
source bytes, reopen without an index, missing and duplicate IDs, incomplete
identity inspection, detached or ambiguous anchors, unsafe targets, old-path
reuse, and unsupported rendering. This is limited F1 evidence. Full Stage 1
acceptance and a durable reference format remain open.
[Reproduction](../manual-tests/links.md#try-the-experimental-stable-link-rename-proof)

The [fresh-copy Notebook smoke test](../manual-tests/portable-notebook.md)
adds limited F1 evidence for byte-preserved Markdown, SVG and WAV, stable note
IDs, relative backlinks, and independent index rebuilds on macOS arm64.

### Stage 2 Desktop

- **Deliverable** · Start with offline Notebook opening and reading. Qualify one shared Rust save against stale writes and uncertain outcomes before expanding to the full Tauri editor, tabs and split panes, Markdown round-trip and external changes. Deliver scoped search, backlinks and evidence navigation before advanced query UI. Qualify Linux/macOS first.
- **Advancement evidence** · Pass E1 on Linux and macOS first. Record startup, memory and latency baselines. Run Windows qualification near the end of v0.1.
- **Progress** · The desktop sidebar can browse folders from the active Notebook listing and reveal the selected note's folder. Fedora and macOS WebView qualification is tracked in the [desktop checklist](../manual-tests/desktop-notebook.md#read-only-folder-navigation).

[Desktop client](01-architecture.md#desktop-client) · [Markdown editing](04-editor-ink-audio.md#editing-markdown) · [Scoped search](05-search-relationships.md#searching-a-notebook-or-workspace)

### Stage 3 Multimodal MVP

- **Deliverable** · Markdown-first and full-page handwriting-first notes, inline ink/audio with three presentation states, explicit links, standalone transcript import, topics and tags, privacy, history/recovery and scoped headless CLI.
- **Advancement evidence** · Pass the local v0.1 release cases, then qualify Windows near the end before release. Qualify the handwritten shortcut separately.

[Multimodal editing](04-editor-ink-audio.md#v01-multimodal-editing-experience) · [Manual imports](07-meeting-sources.md#v01-manual-source-ingestion) · [Local privacy](03-workspaces-privacy-sync.md#v01-workspace-organization-and-privacy)

### Stage 4 Collaboration

- **Deliverable** · Optional Rust service, PostgreSQL, team collections, reviewed publishing and sync.
- **Advancement evidence** · Pass S1, S2 and Q1–Q2 across identities. Restore the server on an empty host.

[Sync](03-workspaces-privacy-sync.md#synchronization-contract) · [Reviewed publishing](03-workspaces-privacy-sync.md#publishing-private-work) · [Shared queries](05-search-relationships.md#database-isolation-and-tests)

### Stage 5 Mobile

- **Deliverable** · Android and iOS clients using the selected bridge and offline replicas.
- **Advancement evidence** · Pass D1. Gate pen editing independently by device. Confirm grant expiry and resumption.

[Client and bridge](01-architecture.md#mobile-and-web) · [Mobile trial](09-research-prototypes.md#p2-choose-one-mobile-client)

### Stage 6 Assisted retrieval

- **Deliverable** · Opt-in OCR and speech recognition, hybrid search, scoped MCP and first provider connector.
- **Advancement evidence** · Pass I3, Q3, full adapter G2 and M1–M2 for each enabled capability. Core use still works offline.

[Recognition](04-editor-ink-audio.md#handwriting-recognition-i3) · [Hybrid retrieval](05-search-relationships.md#hybrid-retrieval-q3) · [Agent scopes](06-agents-extensions.md#agent-scopes-g2) · [Provider adapters](07-meeting-sources.md#provider-adapters-m1)

### Stage 7 Extensions and web

- **Deliverable** · Third-party runtime, more connectors, advanced views and optional self-hosted browser access.
- **Advancement evidence** · Pass X1 and a separate browser security review. Expand only after the core API stabilizes.

[Extensions](06-agents-extensions.md#extension-model-x1) · [Browser access](01-architecture.md#mobile-and-web) · [Connector qualification](07-meeting-sources.md#acceptance-m2)

Stages express dependencies rather than release dates. Basic meeting source and manual import fixtures belong in stage 3. Stages 4–7 remain flexible post-v0.1 candidates. Provider authorization, shared server, mobile and extensions do not gate the standalone release.

## First engineering milestone

Create a synthetic Engineering Workspace containing two users’ private collections and a shared Architecture collection. From a mixed note, save two ink revisions and create a one-way link to a shared design. Rename the shared file, interrupt an attachment write and reopen the collection on an independent machine. Confirm the other user sees the same shared graph as before.

Keep this slice small. A local two-account test service can model grants before the production server exists. Collect the fixture tree, hashes, revision history, filtered event logs, a short capture of the pen interaction and a repeatable test command. Repeat against the production service before declaring collaboration complete.

## Checks for the RuneKnowledge workflow

### N1 Notebook destination

Extend the desktop and capture tests with two Notebooks called Design Reviews, one private and one shared. Begin a private sketch and recording, open the shared Notebook in a second pane and finish saving. Reopen offline. Verify the original private destination, intact strokes and correct audio cue. Confirm the peer sees no private activity.

### N2 Workspace retrieval

Search the private Notebook and then the Engineering Workspace. The first search finds the author’s private proposal. The combined search also finds the shared decision. The peer sees only the decision. Verify equivalent authorized results through the CLI with the GUI closed. Repeat after a rename and an index rebuild.

### N3 Independent operation

On a clean machine without RuneContext, RuneCode, a model or a network connection, open a local Notebook, edit a note, follow a link and export the permitted files. Verify the Markdown, drawing and recording with ordinary tools. Run these checks alongside the existing desktop and multimodal tests.

### Desktop usability checks

Use a fictional fixture and give participants the goal without naming controls. Record completion, assistance, errors and recovery. The opening check applies to the read-only desktop slice. Run the other checks as the corresponding workflows are delivered.

1. **Unassisted opening.** A first-time user opens an existing Markdown folder and reads a specified nested note offline without coaching. [Desktop checklist](../manual-tests/desktop-notebook.md)
2. **Follow evidence and return.** A user finds a decision, follows Show source to the exact permitted passage or recording cue, and returns to the original result and reading position. [Scoped retrieval](05-search-relationships.md#v01-search-topics-and-connected-knowledge)
3. **Clean copied Notebook offline.** On a clean offline machine, a user can read copied Markdown, follow relative links, open the original SVG and play the original audio with ordinary tools and no index. [Portable Notebook checklist](../manual-tests/portable-notebook.md)

## Acceptance register

Each test uses fictional content, a fixed fixture version and explicit expected outcomes. The associated spec defines the full workflow. Record the commit, environment, result and evidence location for every run.

| Case | Exercise | Passing observation |
| --- | --- | --- |
| [F1 · Portability](02-portability-recovery.md#v01-portability-and-local-history-commitments) | Checkout on a clean machine, open with plain tools, delete derived indexes and rebuild. | Same text, accessible originals, approved transcripts and explicit relations. No credentials or caches exported. |
| [F2 · Recovery](02-portability-recovery.md#commit-and-recovery-protocol) | Fault each durable write boundary. Race an external rename, full disk and duplicate operation. | No broken successful save. Earlier content survives. An unattached revision can be recovered. |
| [E1 · Editor](04-editor-ink-audio.md#editing-markdown) | Edit with composition input, keyboard, screen reader and split panes. Switch tabs before save completes. | Correct origin, intact Unicode, unaffected bytes preserved and accessible block controls. |
| [I1 · Ink](04-editor-ink-audio.md#ink-i1) | Write palm-down, erase, undo, rotate, cancel and save twice. Disable ink on a second device. | Two distinct SVGs, second displayed, first recoverable. No stray marks or forced editor. |
| [I2 · Linking](04-editor-ink-audio.md#linking-without-leaving-the-pen-i2) | Disambiguate titles, cancel, move a target and test gesture mode offline. | No unsolicited links. At least 18 of 20 intentional opens, at most one false open in two pages. |
| [I3 · OCR](04-editor-ink-audio.md#handwriting-recognition-i3) | Test normal and rushed handwriting, then replay stale results after a correction. | At least four of five terms per page, quicker correction than manual summary, no overwritten edits or off-state traffic. |
| [A1 · Audio](04-editor-ink-audio.md#timeline-contract) | Record, pause, annotate, resume, interrupt, recover and seek by cue. | Playable committed media. Pause gap shown honestly. Resume mapping matches the worked example. |
| [S1 · Privacy](03-workspaces-privacy-sync.md#release-test-s1) | Run the two-account link, rename, revoke and offline replay protocol. | No restricted edge, count, title or payload observable by the peer or team service. Private text remains. |
| [S2 · Conflicts](03-workspaces-privacy-sync.md#proposed-server-protocol) | Deliver note before asset and in reverse. Concurrently edit ink and delete versus edit text. | Pending placeholders recover. Both versions survive. Tombstones prevent silent recreation. |
| [D1 · Mobile](01-architecture.md#mobile-and-web) | Open offline, resume through OS interruption, then sync with a changed grant. | Read allowed files, search and play. No lost acknowledged edit or stale upload. |
| [Q1–Q2 · Queries](05-search-relationships.md#query-language-and-views-q1) · [Traversal](05-search-relationships.md#typed-relationships-q2) | Replay identical filters, cursors, nulls and graph cycles on both stores. | Same authorized structured results. Bounded traversal, visible truncation and no hidden counts. |
| [Q3 · Ranking](05-search-relationships.md#hybrid-retrieval-q3) | Compare labeled decisions against exact and approximate retrieval with narrow grants. | Record recall at ten, latency and underfill. Require zero unauthorized records. Decide recall threshold before launch. |
| [G1–G2 · Agents](06-agents-extensions.md#agent-scopes-g2) · [CLI](06-agents-extensions.md#proposed-cli-schema-v1--product-v01-g1) | Run CLI without GUI, replay an operation, forge approval and submit hostile transcript instructions. | Stable JSON, a single write, stale revision rejected and no extra tool actions. |
| [M1–M2 · Meetings](07-meeting-sources.md#acceptance-m2) · [Providers](07-meeting-sources.md#provider-adapters-m1) | Replay notifications, late corrections, missing files, permission loss and a recurring series. | One record per occurrence, distinct revisions, no leaked attachment or duplicate downstream action. |
| [X1 · Extensions](06-agents-extensions.md#extension-model-x1) | Revoke a running extension, deny network, exceed CPU and memory limits and roll back. | Responsive editor, enforced denial, recoverable extension state and no partial commit. |

## Performance budgets

These are initial targets. For timed operations use p95 unless otherwise specified. Report median, p95, p99, sample count and worst cases. Record failures and timeouts. Never average across devices to hide a slow platform.

| Operation | Target | Measurement boundary |
| --- | --- | --- |
| Cold and warm start | Under 500 ms cold, under 150 ms warm | Launch to editable note with an existing index. Report first-ever indexing separately. |
| Open note | Under 50 ms | Selection to editable frame for an indexed text note. |
| Local search | Under 50 ms | Request to first usable results in a 100,000-note fixture. |
| Backlinks and structured queries | Under 20 ms and 100 ms respectively | Request to first authorized result page. Record plan and selectivity. |
| Gesture picker | Within 150 ms | Recognition to first visible picker frame. Track recognition delay independently. |
| Pen latency | Under 20 ms where supported | Physical input to visible ink. Use high-speed video or calibrated tracing. |
| Scrolling and drawing | 60 FPS baseline, 120 FPS stretch | Record frame distribution, refresh rate and missed frames with the pen active. |
| Desktop idle | Below 1% CPU and 150 MB memory target | After indexing settles, sample a fixed idle interval. Include the WebView process tree and document accounting. |
| Index rebuild | Editing remains usable | Run a full rebuild while typing and saving. Track stalls, queue age, throughput and peak memory. |

Generate 1,000, 10,000 and 100,000-note corpora from a fixed seed plus a million-note stress run. Include long documents, Unicode, duplicate titles, dense cycles, deep folders, thousands of SVGs, long recordings and restricted sources. Benchmark normal and degraded storage, cached and cold reads, background sync, interrupted indexing and offline starts.

Use release builds on a representative pen-enabled Linux device, macOS and, near the end of v0.1, Windows. Test representative Android/iOS devices when mobile work begins. Record CPU, RAM, storage, display refresh, OS, runtime, power mode and fixture hash. Run quick deterministic checks per change and scheduled full device and corpus runs. Collect enough repetitions for meaningful percentiles and label small samples.

## Optional integration verification

### R1 Read and propose

Apply this test only to the future Rune adapters. Use synthetic records for a two-attempt API limit and a proposal for three. Confirm that a private draft cannot enter the export. A reviewed proposal must leave the current specification unchanged until RuneContext accepts it. Repeat delivery, change the target revision and revoke access in separate runs. Check for a single proposal, a stale-revision warning and a denied transfer, respectively.

### R2 Verify and trace

Confirm that a published decision cannot start RuneCode. With a separately authorized test run, follow the result back to the accepted specification revision and permitted evidence. Disconnect both companions and repeat [N3](#n3-independent-operation). These integration checks do not delay the standalone MVP.

## Release and recovery

Reject a release on reproducible silent data loss, cross-scope disclosure, wrong-target writes, unauthorized actions or failed restoration. Investigate a material latency regression against a matched baseline. Document an exception with measured user impact, owner and retest condition before revising a target.

Restore original files, manifests, protected database backup, roles and secrets via separate recovery channels. Verify grants in isolation, replay deletions since the snapshot, rebuild disposable indexes, compare checksums and only then resume sync. Test a prior-version client against the restored schema in read-only mode. Publish supported platforms, known gaps and rollback steps with the release.

## Related contracts

Change the related test whenever a contract changes.

- [Runtime](01-architecture.md)
- [Files](02-portability-recovery.md)
- [Collaboration](03-workspaces-privacy-sync.md)
- [Capture](04-editor-ink-audio.md)
- [Queries](05-search-relationships.md)
- [Agents](06-agents-extensions.md)
- [Meeting imports](07-meeting-sources.md)
