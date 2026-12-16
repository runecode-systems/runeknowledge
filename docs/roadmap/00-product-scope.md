# Start here — Product scope and decisions

[Roadmap](overview.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 00

Product goal. RuneKnowledge is a local-first, connected knowledge workspace for individuals, teams and their authorized agents. Trace a decision from its original sketch, recording and discussion to its implementation. Keep the Markdown and original files readable after uninstalling the application.

Status. Design v0.3 locks the v0.1 product scope and documents the release model, while preserving the earlier product naming, vocabulary and responsibilities. Interfaces and verification targets remain proposals until tested. This plan makes no claim of shipped functionality or measured performance.

## Locked MVP scope — product v0.1

Release policy. v0.1 is the first usable, standalone RuneKnowledge MVP. The following nine capabilities are the locked product scope. Their observable acceptance criteria are in the [v0.1 release checks](08-delivery-verification.md#v01-release-gate-and-living-roadmap) and their detailed contracts are in the domain documents. Implementation details and proposed performance budgets still require validation. Any change to the locked scope is an explicit product decision.

- **[Desktop](01-architecture.md#v01-architecture-and-platform-order).** Develop and test on Linux and macOS first. Keep the shared Rust core and Tauri architecture portable from day one. Bring Windows support and qualification in near the end of MVP implementation, before declaring v0.1 complete. Personal capture, editing, search, recovery and CLI work offline without an account, server or model. ([V01-1](08-delivery-verification.md#v01-1-desktop-and-organization))
- **[Notebooks and Workspaces](03-workspaces-privacy-sync.md#v01-workspace-organization-and-privacy).** Support multiple Workspaces, each presenting multiple Notebooks with nested folders. Collections own the files, access boundary and index. A Notebook inherits its collection's audience and a Workspace combines authorized collections without copying or widening access. Private and shareable-designated collections coexist locally. Production team sync is later. ([V01-1](08-delivery-verification.md#v01-1-desktop-and-organization))
- **[Markdown editor](04-editor-ink-audio.md#editing-markdown).** Aim for the fluid, user-first editing quality of Obsidian and Notion while building an independent interface. Ship live inline rendering, source editing, slash commands, keyboard shortcuts, clipboard and drag-and-drop attachments, tabs and split panes, autosave, undo and redo. Preserve untouched Markdown and keep editing responsive during indexing and media capture. ([V01-2](08-delivery-verification.md#v01-2-editor))
- **[Handwriting and sketches](04-editor-ink-audio.md#v01-multimodal-editing-experience).** Support both Markdown-first notes with inline editable ink and full-page handwriting-first notes with embedded Markdown cards. Both modes use the same note identity, content blocks, stable anchors, file formats and revision operations. Inline content supports a collapsed indicator, rendered preview and expanded full-page editing, including a collapse-all option for review. Basic position and resize support for Markdown cards in a handwriting canvas belongs in v0.1. Advanced canvas layouts remain later. ([V01-3](08-delivery-verification.md#v01-3-ink))
- **[Audio and transcripts](04-editor-ink-audio.md#audio-and-synchronized-notes-a1).** Record or import an audio clip at a specific note anchor, with inline playback, collapse/preview/expanded controls and a durable original. Preserve timing and allow seeking to a supported timestamp. Manually import complete meeting or lecture transcripts as standalone searchable sources alongside their original files, with optional verified recording alignment. Reference a transcript or passage through links and backlinks. Support manual topics/tags, simple local suggestions using existing tags and metadata, and dynamic grouping across content types. Users can override suggestions. No mandatory recognition or AI. ([V01-4](08-delivery-verification.md#v01-4-audio-and-transcripts))
- **[Search, links and backlinks](05-search-relationships.md#v01-search-topics-and-connected-knowledge).** Search a Notebook, Workspace or all authorized Workspaces by title, Markdown and transcript text, tags, topics and metadata, with structured filters and exact result anchors or timestamps. Use local incremental SQLite indexes. Link to a note, section, ink block or source interval using stable IDs and portable references. Provide typed relationships and an authorized backlink panel. Limit unrecognized media search to captions, tags and other available text. Interactive graph visualization and semantic discovery are later candidates. ([V01-5](08-delivery-verification.md#v01-5-retrieval))
- **[Privacy and one-way links](03-workspaces-privacy-sync.md#one-way-links).** Enforce private and shareable collection boundaries in search, references, previews, counts, exports and CLI operations. Private links to authorized shareable content remain source-owned and invisible to other viewers, including their existence. Test the invariant with two independent scoped identities before production sync. No automatic transmission of private data. Application-managed at-rest encryption is a potential post-v1.0 feature, outside v0.1. OS filesystem protections remain applicable. ([V01-6](08-delivery-verification.md#v01-6-privacy))
- **[Portable files, history and recovery](02-portability-recovery.md#v01-portability-and-local-history-commitments).** Use standard Markdown, self-contained editable SVG, original standard media and documented sidecar metadata. Ordinary tools must be able to read or play the originals, and RuneKnowledge must add value through its UX, indexing and relationships. Preserve stable identities and meaningful revision history with compare and restore, recover interrupted writes, protect last committed content and export/restore an authorized collection or Workspace without needing the derived index. Do not require Git or a proprietary database to access the knowledge. ([V01-7](08-delivery-verification.md#v01-7-portability-history-and-recovery))
- **[Headless CLI for agents](06-agents-extensions.md#v01-headless-agent-interface).** Use the same Rust domain engine as the desktop app. Support scoped search, read, query, link/backlink traversal, creation and authorized draft edits, and proposals against approved records. Return versioned machine-readable JSON with stable IDs, revisions, source citations and review state. Require explicit destination and actor, reject stale writes and preserve approval authority. Work with the GUI closed and without an external agent service. ([V01-8](08-delivery-verification.md#v01-8-cli))

Release threshold. Only mark v0.1 complete on evidence from `main` after the corresponding local acceptance cases pass and clean installation, offline use, restoration and cross-platform desktop qualification are demonstrated. Live team collaboration, production synchronization, mobile applications, automated recognition and capture, semantic retrieval, visual graphs, MCP, private APIs and third-party product integrations do not gate v0.1.

## What do we know, and how does it all connect?

- **Notebook.** Write, sketch, record and revisit related notes. A note can link a paragraph or drawing to the moment it was discussed. The original recording and the reviewed wording remain distinct.
- **Workspace.** Bring private and shared collections into one view. Search across permitted sources, follow a decision to its evidence and see which work it affects. A collection controls access, synchronization and retention.
- **Example.** In the Engineering Workspace, open the private Design Reviews Notebook. The shared Team Architecture collection is visible alongside it. Linking a private sketch to a team design leaves the team’s view unchanged.

## Start with one workflow

An engineer opens a Notebook and types a private meeting note, sketches an API state diagram and links it to the team’s design. A recording captures the discussion. Later the engineer uses a timestamp to check the evidence and publishes just the approved decision. Another engineer can trace that decision to permitted evidence. The private draft, its backlink and even its existence stay out of the team workspace.

A coding agent should be able to ask which clients, tests and documents a library change affects, follow typed dependencies, cite the current approved decision and propose an update. It must distinguish an inference from a decision. The same operation must work with the graphical client closed.

Build first. Run the [first engineering milestone](08-delivery-verification.md#first-engineering-milestone) using synthetic notes, two identities, two ink saves, a shared rename and a forced interruption. This tests the hardest promises before investing in a full editor, a production server or external connectors.

## How the three Rune products work together

- **RuneKnowledge.** What do we know, and how does it all connect? Preserve original sources, personal and shared notes, relationships, review history and the reasoning behind decisions.
- **RuneContext.** What does someone or something need to know to work on this project correctly? Maintain the project’s authoritative specifications, standards, change records and context bundles.
- **RuneCode.** How do we safely and reliably accomplish the work? Plan and execute approved changes, verify outcomes and retain the evidence of execution.
- **Independence.** RuneKnowledge must work on its own. RuneContext can serve other tools and manual workflows. RuneCode can use RuneContext without requiring RuneKnowledge. These responsibilities guide future redesigns of the companion projects. Their current internals do not constrain this MVP.

## Suite map

- [Rust engine and client architecture](01-architecture.md). Module boundaries, save and index flow, text editing, desktop and mobile choices, web scope and deployment modes.
- [Portable files, identity and recovery](02-portability-recovery.md). Canonical records, example Markdown, cross-collection links, external edits, asset commit protocol, crash recovery and migration.
- [Workspaces, sharing and synchronization](03-workspaces-privacy-sync.md). Notebook organization, Workspace access, private links, reviewed publication, offline grants, sync conflicts and a two-account privacy test.
- [Markdown, handwriting and audio](04-editor-ink-audio.md). Pen interaction, SVG revisions, the bracket gesture, optional recognition, audio recovery and timestamp alignment.
- [Search, graphs and database design](05-search-relationships.md). SQLite and PostgreSQL responsibilities, index records, query semantics, relationship traversal, permissions and optional pgvector retrieval.
- [Agents, APIs and plugins](06-agents-extensions.md). CLI and agent proposals, permissions, extensions and optional exchanges with RuneContext and RuneCode.
- [Meeting imports and knowledge review](07-meeting-sources.md). Teams, Zoom and Google Meet adapters, occurrence identity, ingestion, evidence, change review and retention.
- [Delivery plan and verification](08-delivery-verification.md). Build order, release gates, acceptance cases, performance targets, benchmark fixtures and restoration exercises.
- [Reference projects and prototype decisions](09-research-prototypes.md). Product vocabulary, visual direction, comparative research, prototype trials and the evidence needed to revisit a choice.

## Decision register

A requirement is an observable outcome. A baseline is the preferred implementation direction. A proposal is a testable starting point. Deferred capabilities have no initial release commitment.

| ID and status | Decision | Why it matters |
| --- | --- | --- |
| [D01](09-research-prototypes.md#what-to-study) · Requirement | Build independently. Learn from relevant products without forking an application. | Retain control of product behavior, formats, dependencies and performance. |
| [D02](01-architecture.md#v01-architecture-and-platform-order) · Requirement | Personal work is usable offline without an account, a service or an AI model. | An outage cannot block capture, recovery or ordinary reading. |
| [D03](02-portability-recovery.md#authoritative-data) · Requirement | Preserve Markdown, original artifacts and explicit relationships in portable files, subject to access and retention. | Rebuild derived indexes without losing accepted knowledge. |
| [D04](04-editor-ink-audio.md#v01-multimodal-editing-experience) · Requirement | Typed text, editable ink and audio share the same note, source and revision model. | All three can be linked and used as evidence even without recognition. |
| [D05](03-workspaces-privacy-sync.md#workspace-model) · Requirement | Collections control ownership, permissions and sync. A workspace combines authorized collections. | Personal notes can point to shared knowledge without a public backlink. |
| [D06](01-architecture.md#desktop-client) · Baseline | Rust library and CLI first. Tauri 2, Vue 3, strict TypeScript and CodeMirror 6 for desktop. | Keep one set of semantics and test the expensive rendering paths directly. |
| [D07](05-search-relationships.md#storage-decisions) · Baseline | SQLite on devices. PostgreSQL for optional multi-user coordination. One bounded query language. | Offline operation and shared concurrency can evolve independently. |
| [D08](06-agents-extensions.md#write-lifecycle) · Requirement | Humans and agents can contribute through the same operations. Preserve authorship, evidence and review state. | Generated material cannot silently become an approved decision. |
| [D09](09-research-prototypes.md#dependency-and-decision-record) · Baseline | Audit dependencies and write product-specific behavior. Reuse qualified foundations. | Avoid unnecessary packages and avoid maintaining a custom text engine, codec or cryptographic primitive. |
| [D10](07-meeting-sources.md#reliable-processing) · Baseline | Use explicit grants for all processors. Collect authorized meeting artifacts after the event. | Minimize access, keep recognition optional and keep private notes out of team imports. |

- **D11 (Decision).** Use RuneKnowledge for the product and project. Describe it as a local-first, connected knowledge workspace. Use Notebook and Workspace in the interface. See the proposed [Notebook mapping to a folder or collection root](03-workspaces-privacy-sync.md#notebook-organization-and-audience).
- **D12 (Decision).** Keep the three products independently deliverable. Each authoritative record has one owner. Refer to external revisions and submit proposals to their owner. See the [optional exchange](06-agents-extensions.md#optional-exchange-with-runecontext-and-runecode) and its [verification](08-delivery-verification.md#optional-integration-verification).
- **D13 (Baseline).** Deliver capture, linking, search and source inspection independently of AI. Assisted recall should explain matches. Synthesis should cite sources, identify uncertainty and distinguish proposals from approved decisions. Review is required before publishing an inferred decision. See [evidence and uncertainty](05-search-relationships.md#answering-a-question-with-evidence).

## What ships together

v0.1 is defined by the locked scope above and the [release gates](08-delivery-verification.md#v01-release-gate-and-living-roadmap). Each required workflow is standalone and usable offline. Collaboration examples elsewhere describe the architecture and later product vision.

Platform commitments. Linux and macOS are the initial development and test platforms, with Windows qualified at the end of v0.1 implementation. Android and iOS remain product targets after v0.1, with device-specific pen qualification. Team contribution, optional self-hosting and scoped agent access remain architectural responsibilities.

v0.2 onward — living pre-v1.0 roadmap. Use real v0.1 usage and feedback to add, reprioritize or defer features as needed. Candidate areas include live sharing and sync, mobile maturity, optional OCR and speech recognition, semantic search and automatic topic discovery, graph views, meeting import automation, APIs/MCP and product integrations. v1.0 is the threshold at which the product feels stable, complete for its intended use and ready for broad daily community use. No frozen v1.0 checklist or date. Revisit application-managed encryption as a post-v1.0 option if demanded. Other later candidates include a web client, marketplace, advanced canvas, PDF annotation and managed hosting.

## Open decisions

| Question | Current preference | Evidence needed |
| --- | --- | --- |
| [Mobile UI](09-research-prototypes.md#p2-choose-one-mobile-client) | Flutter with Rust, compared against Tauri Mobile | P2 on Android and iOS. Measure capture fidelity and maintenance cost. |
| [Pen rendering](09-research-prototypes.md#p1-pen-and-text-on-the-same-surface) | Canvas in the active editor, native surface if needed | P1 on Fedora first, with macOS desktop behavior tested early and Windows pen qualification near the end of v0.1. Preserve keyboard editing and accessibility. |
| [Portable identifiers](09-research-prototypes.md#p4-original-files-and-recognition) | Stable IDs, relative links and source-owned records for richer references | P4 round trip with unmanaged edits, duplicate IDs and a second reader. |
| [Shared retrieval](09-research-prototypes.md#p3-storage-and-privacy) | Relational edges and full-text search, pgvector when justified | P3 plus a labeled retrieval set, permission isolation and latency results. |
| [First provider](09-research-prototypes.md#p5-meeting-automation) | Meet for a personal pilot or Teams for an organizational pilot | P5 with an authorized test tenant. Verify access and recovery before choosing. |
| [Organizational offline policy](03-workspaces-privacy-sync.md#revocation-and-offline-limits) | Allow replicas only under explicit grants | Define expiry, key custody, backup deletion and residual-copy risk before rollout. |

## Keeping the documents aligned

The domain spec owns behavior. The verification plan owns the test procedure. If a change affects a requirement, record the supporting evidence, update this register, change the affected domain document and revise its test in the same review. Example commands, schema fields and performance budgets remain proposals until validated.
