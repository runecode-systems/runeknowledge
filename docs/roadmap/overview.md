# RuneKnowledge roadmap

RuneKnowledge is a local-first, connected knowledge workspace. It connects notes, sketches, recordings and decisions while keeping Markdown and original files usable with ordinary tools.

**Design v0.3** is the revision of the specification. **Product v0.1** is the planned standalone MVP. The detailed chapters describe scope, proposed interfaces and verification targets.

## Upcoming

### v0.1

The standalone MVP has nine locked capabilities. Changes require an explicit product decision. [Product scope](00-product-scope.md#locked-mvp-scope--product-v01)

- [ ] Develop the [offline desktop application](01-architecture.md#v01-architecture-and-platform-order) on Linux and macOS first, then qualify Windows before release. Core workflows run without an account, server or model. [V01-1](08-delivery-verification.md#v01-1-desktop-and-organization)
- [ ] Organize knowledge in multiple [Workspaces and Notebooks](03-workspaces-privacy-sync.md#v01-workspace-organization-and-privacy) with nested folders and clear write destinations. [V01-1](08-delivery-verification.md#v01-1-desktop-and-organization)
- [ ] Support [live and source Markdown editing](04-editor-ink-audio.md#editing-markdown), commands and shortcuts, clipboard and drag-and-drop attachments, tabs, splits, autosave and undo/redo. [V01-2](08-delivery-verification.md#v01-2-editor)
- [ ] Support [Markdown-first and handwriting-first notes](04-editor-ink-audio.md#v01-multimodal-editing-experience) with editable ink, embedded Markdown cards and collapsed, preview and expanded states. [V01-3](08-delivery-verification.md#v01-3-ink)
- [ ] Record or import [anchored audio](04-editor-ink-audio.md#audio-and-synchronized-notes-a1), play and seek where timing is verified, import [standalone transcripts](07-meeting-sources.md#v01-manual-source-ingestion) and group content by topics and tags. [V01-4](08-delivery-verification.md#v01-4-audio-and-transcripts)
- [ ] Provide [scoped search](05-search-relationships.md#v01-search-topics-and-connected-knowledge), structured filters, stable links, typed relationships and authorized backlinks. [V01-5](08-delivery-verification.md#v01-5-retrieval)
- [ ] Enforce [collection privacy and one-way private links](03-workspaces-privacy-sync.md#one-way-links) across search, previews, counts, exports and CLI operations. [V01-6](08-delivery-verification.md#v01-6-privacy)
- [ ] Keep [portable originals and meaningful revision history](02-portability-recovery.md#v01-portability-and-local-history-commitments) with compare, restore, interrupted-write recovery, export and clean-system restoration. [V01-7](08-delivery-verification.md#v01-7-portability-history-and-recovery)
- [ ] Provide `rkn` as a full [offline headless CLI](06-agents-extensions.md#v01-headless-agent-interface) for scoped retrieval, draft writes and reviewed proposals through the shared Rust engine. [V01-8](08-delivery-verification.md#v01-8-cli)

Release requires passing acceptance cases, clean installation, offline use, restoration and desktop platform qualification. [Delivery plan and release checks](08-delivery-verification.md#v01-release-gate-and-living-roadmap)

Start with opening and reading an existing Notebook offline. Qualify one safe shared Rust save before the full editor. Deliver scoped retrieval with Show source and a clear return path before advanced query UI. [Desktop sequence and usability checks](08-delivery-verification.md#stage-2-desktop)

### v0.2 onward

These candidates have no individual release assignments. Priorities will follow v0.1 usage, defects and feedback.

- Live collaboration, reviewed publishing, synchronization and optional self-hosting. [Workspace and sync design](03-workspaces-privacy-sync.md)
- Android and iOS clients with device-specific pen qualification. [Mobile architecture](01-architecture.md#mobile-and-web)
- Advanced stylus gesture and custom-command shortcuts, including configurable hover sequences and supported multi-button combinations. [Ink UX](04-editor-ink-audio.md#advanced-stylus-gestures-later-candidate)
- Optional OCR, speech recognition and assisted retrieval. [Recognition](04-editor-ink-audio.md#handwriting-recognition-i3) · [Hybrid retrieval](05-search-relationships.md#hybrid-retrieval-q3)
- Semantic search, automatic topic discovery and interactive graph views. [Search and relationships](05-search-relationships.md)
- Meeting automation and provider connectors. [Meeting sources](07-meeting-sources.md#provider-adapters-m1)
- MCP, private APIs, extensions and optional RuneContext and RuneCode integrations. [Agent and extension interfaces](06-agents-extensions.md)
- Web access, a marketplace, advanced canvas layouts, PDF annotation and managed hosting. [Release policy](00-product-scope.md#what-ships-together)

### v1.0

v1.0 is the threshold for stable, well-rounded daily community use. The readiness checklist remains open.

### Beyond v1.0

Explore application-managed at-rest encryption and key custody if demand warrants it. Any design must preserve authorized export and recovery. [Portability and local history](02-portability-recovery.md#v01-portability-and-local-history-commitments)

## Complete

### v0.1 groundwork

- [x] Byte-exact Markdown CLI foundation. The `rkn` developer preview reads and splices a single existing UTF-8 Markdown file while preserving bytes outside the edit. [Developer preview](../cli/notebook.md#read-and-splice)
- [x] Read-only Notebook inspection. The `rkn` developer preview lists readable UTF-8 Markdown in unmanaged directories and reads listed paths, including nested notes. [Example walkthrough](../manual-tests/notebook.md#list-and-read-the-example-notebook)
- [x] Experimental note ID resolution. The `rkn` developer preview resolves an explicit frontmatter ID within a selected Notebook when complete read-only inspection finds a unique match, including after a rename. [Example walkthrough](../manual-tests/links.md#resolve-an-id-and-find-relative-backlinks)
- [x] Literal Notebook search. The `rkn` developer preview scans Markdown within one Notebook and returns bounded excerpts with source paths and line numbers. [Example walkthrough](../manual-tests/search.md#search-a-notebook)
- [x] Synthetic SQLite/FTS5 rebuild proof. Opt-in tests verify full rebuilds, external edit reconciliation and recovery from discarded index state. [Prototype evidence](09-research-prototypes.md#rebuildable-sqlitefts5-proof)

Product v0.1 remains upcoming until the full release gates pass. No later releases have shipped.

## Detailed specifications

- [00 · Product scope and decisions](00-product-scope.md)
- [01 · Rust engine and client architecture](01-architecture.md)
- [02 · Portable files, identity and recovery](02-portability-recovery.md)
- [03 · Workspaces, sharing and synchronization](03-workspaces-privacy-sync.md)
- [04 · Markdown, handwriting and audio](04-editor-ink-audio.md)
- [05 · Search, graphs and database design](05-search-relationships.md)
- [06 · Agents, APIs and plugins](06-agents-extensions.md)
- [07 · Meeting imports and knowledge review](07-meeting-sources.md)
- [08 · Delivery plan and verification](08-delivery-verification.md)
- [09 · UX research and prototype decisions](09-research-prototypes.md)
