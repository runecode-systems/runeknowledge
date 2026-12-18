# Search, graphs and database design

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 05

Query contract. A saved view, CLI request and agent query must agree about which records the caller can see. Run a small, read-only query language against SQLite locally and PostgreSQL on the optional service. Start with a typed plan shared in Rust. The syntax below is provisional.

## v0.1 search, topics and connected knowledge

Search scope. Offer This Notebook, This Workspace and All authorized Workspaces as visible, explicit choices. Deduplicate mounts by collection-qualified identity. Use incremental SQLite full-text and metadata indexes for title, Markdown, accepted transcript text, captions and other available text. Filter by tag, topic, type, date, collection, review state and typed relationships. Present a matching block, transcript cue or source timestamp when available rather than forcing the user to locate it manually. Use readable snippets and clear index coverage indicators.

Deliver scoped retrieval and evidence navigation before advanced query UI. The shared Rust engine owns retrieval and authorization. The client owns scope selection, result presentation and navigation history. A decision result offers a plain **Show source** link to the exact permitted evidence when available. Back returns to the original result, selection and scroll position.

Topics and tags. Support manual labels and topics across Markdown notes, handwriting, sketches, recordings and standalone transcript records, using the same metadata model. Reuse stable tag/topic identities inside their permitted scope. Group matching content dynamically and permit manual reassignment, rename and removal. Provide simple offline suggestions based on existing tags, keywords and source metadata. Show suggestions separately until accepted or explicitly configured by the user. User overrides prevail. Semantic generation of new topics and relationship discovery are optional later candidates, not a dependency on a model for v0.1.

References. Allow link selection to whole notes, stable sections and blocks, ink assets, transcript passages and recording intervals. Support typed, directed relationships (such as references, depends_on, implements, supersedes and derived_from) with explicit inverse labels. Store the source-owned edge and index reverse edges only from the current viewer's authorized sources. Offer a navigable backlink panel and source evidence, including pinned revisions for citations. A rename or folder move within a collection resolves by stable identity. Unavailable targets remain explicit.

Release boundary. v0.1 requires exact/full-text and structured retrieval, portable links, typed relationships, topic/tag grouping and backlink navigation with the GUI and CLI agreeing. Use text or metadata for unrecognized media. Interactive graph visualizations, advanced semantic retrieval, embeddings and automated inference are flexible post-MVP candidates. PostgreSQL applies only when the optional collaboration service is built.

## Storage decisions

Use SQLite per local collection for incremental indexes and FTS5 search. Keep durable outbox and recovery state separate from the disposable search index. Never sync an active SQLite file. Rebuild from the authorized files and explicit metadata described in the [portable format](02-portability-recovery.md#proposed-portable-format-v1).

Use PostgreSQL for shared membership, policy, durable change sequences, collaboration history, worker claims, indexes and shared queries. Keep large immutable originals in protected file or object storage. Store digests and authorized references in the database. A rebuild of search tables must never remove role grants, revision history or queued writes.

Use ordinary indexed edges plus recursive queries in SQLite and PostgreSQL. The planning baseline records that the upstream PostgreSQL 19 revert removed SQL/PGQ from the release branch. Recheck upstream support before choosing a graph backend and keep `GRAPH_TABLE` out of runtime dependencies. Re-evaluate native graph support, Apache AGE or an independent graph store only if representative workloads fail the published budgets.

## Proposed logical records

These are logical keys. Every reference is collection-qualified. Use normalized fields for frequent filters and typed extension properties for uncommon data. Maintain a versioned schema independently of the portable files.

| Record | Key and relevant fields | Primary access path |
| --- | --- | --- |
| Note | Collection, note, revision, path, title, kind, modified, review state | Unique logical ID. Path lookup and type/date filters. |
| Block | Collection, note, block, source revision, span, kind, anchor | By note and position. Reject stale spans on write. |
| Artifact revision | Collection, artifact, revision, digest, type, locator, duration | Exact revision and retained history. |
| Transcript cue | Artifact revision, cue, start and end ms, text, speaker, status | Time seek and accepted-text search. Drafts isolated. |
| Edge | Source identity and revision, kind, target identity, evidence | Forward and reverse indexes. Private edges stay private. |
| Property and task | Owner, key, typed value, state, due date and optional assignee | Equality, range and state scans. Preserve missing values. |
| Search segment | Collection, owner, revision, chunk, text offsets, index generation | Text lookup, snippet and durable citation. |
| Embedding | Segment, content hash, model, dimensions and generation | Optional similarity index partitioned by policy and model. |

## Index lifecycle

Parse changed documents into blocks, references and search fragments. Validate the source revision just before replacing its old rows. Commit the replacement and index watermark together. Requeue superseded work. Keep unresolved destinations for later repair. Deletion removes the document from active results and invalidates dependent previews and embeddings.

For an initial build, prioritize open and recently used documents. Report incomplete coverage, then scan the remainder in bounded batches. Rebuild into a shadow index, apply intervening changes, validate counts and digests and switch generations. Continue using the last valid generation with a freshness indicator until the switch.

Mounting a collection twice must not double its results. Recompute permission-filtered connections when mounts or grants change. A superseded historical decision remains discoverable when requested. Prefer current approved material for default answers.

## Query language and views Q1

Accept a limited grammar for a source, explicit scope, typed predicates, projection, ordering and bounded limit. Support comparisons, conjunction, disjunction, dates, membership and link predicates. Resolve human-readable aliases to stable IDs. Reject ambiguous names. Do not pass user SQL, scripts or executable document content to either database.

### Example requests

```text
FROM decisions WHERE status = "pending" ORDER BY created DESC LIMIT 30
FROM ink WHERE transcript IS NULL ORDER BY created DESC LIMIT 20
FROM tasks WHERE project = "Atlas" AND state = "open" LIMIT 50
FROM notes WHERE links_to("c2/n8") AND visibility = "private" LIMIT 25
FROM notes WHERE author.kind = "agent" AND review = "pending" LIMIT 20
```

Map fields through a documented schema. Store timestamps in UTC with explicit local calendar context for date filters. Missing fields match IS NULL. Use a defined case-folding and sort policy with collection and record IDs as final tie breakers. Return opaque, scope-bound cursors. A stale generation requires a fresh query. Reject unsupported predicates with a field-level diagnostic.

Filter and authorize each source before ranking, snippets, aggregation and pagination. Parameterize database queries. Restrict maximum depth, visited nodes, rows, elapsed time and memory. Proposed interactive defaults are 50 rows and two hops. Report truncation and missing offline sources. A query must distinguish an empty set from incomplete coverage.

Saved views keep the declarative query and presentation separately. Render tables, task lists and backlink panels first. Later add boards, timelines, dashboards and personal, shared, combined or neighborhood graphs. Re-evaluate with the current viewer’s rights. Never publish the author’s cached private results as part of a shared view.

## Searching a Notebook or Workspace

- **This Notebook.** Limit matches to the selected group of notes in its collection. Keep that scope visible next to the search box. An empty result stays empty until the user widens the search. A link to an outside source may be followed only if that source is accessible.
- **This Workspace.** Search the caller’s authorized collections together. Identify each result by collection and note, then group matching blocks and recording cues under that note. A private author can see a draft beside the published decision. A teammate sees only the shared record, with no hint that a private draft exists.

## Typed relationships Q2

The experimental [`rkn backlinks ROOT NOTE_ID`](../cli/links.md#inspect-relative-markdown-backlinks)
command lists source paths and line numbers for a bounded subset of relative
Markdown links in one local Notebook. It resolves the target ID during a
complete, read-only scan and matches links against the target's current path.
Moving a note can leave its incoming paths unresolved. The portable, source-owned
stable relationship representation and authorized graph traversal remain planned.

Start with references, depends_on, implements, supersedes, contradicts, derived_from, explains, requires_update, validated_by and related_to. Document direction and inverse display labels. Keep author assertions distinct from generated suggestions. Ignore unreviewed inferred edges in authoritative traversal by default.

```text
FROM graph START AT "c2/n8" TRAVERSE depends_on, requires_update DEPTH 3
```

Follow only permitted edges and visible nodes. Track visited identity and direction, bound cycles and include the supporting path for each result. Example fixture has API depending on Library, Library requiring updates to Mobile and Docs, and Mobile referring back to API. The traversal returns Library, Mobile and Docs once. A private annotation pointing at API must never inflate the shared degree.

## Answering a question with evidence

Example. “Why did the API retry limit change, and which clients need updates?” Start with the current approved decision. Link to the exact passage or recording interval that explains it. For each affected client, show the relationship path that supports the claim. Distinguish an explicit requirement from an inferred impact.

Conflicting sources. If the meeting summary suggests three attempts but the approved specification says two, show two as the current requirement and label three as a proposal. If the current specification cannot be verified, report that uncertainty. Keep the original citation intact and avoid exposing restricted source details.

## Hybrid retrieval Q3

Start with exact title, ID, full-text, metadata and link search. For a query about a decision, rank direct evidence and approved current records alongside textual matches. Supply source identity, revision, snippet and time or block location with each hit. Return a transparent explanation such as title match or approved decision linked to the current project.

Add pgvector for authorized shared semantic retrieval. Benchmark exact search against approximate HNSW or IVFFlat using a labeled set and restrictive permission filters. Measure recall, underfilled result sets, latency and memory. Avoid mixing dimensions or model generations. A model change creates a new generation. Missing embeddings must never block exact search.

For mixed private and shared queries, prefer authorized local replicas. Send only explicitly permitted search terms to a server. Merge permitted candidate lists locally with a documented ranking strategy. Treat embeddings, query logs and caches as sensitive data. No default export to a model or vector service.

## Database isolation and tests

Enforce application policy and PostgreSQL row-level security with a non-owner role lacking bypass privileges. Set and clear identity inside transaction scope. Test pooled connection reuse and background jobs. Apply equivalent access checks to file storage and search APIs. Verify grants again when fetching the underlying evidence.

Run the same fixture on both backends and compare accessible IDs, typed predicates, sorting, cursors, cycle handling and null semantics. Score full-text and semantic ranking separately because tokenization and relevance can differ. Repeat after an external edit, revocation and full rebuild. See [performance targets and benchmark fixtures](08-delivery-verification.md#performance-budgets) and [release criteria](08-delivery-verification.md#release-and-recovery).

## Related contracts

- [Stable references and pinned citations](02-portability-recovery.md#identity-and-link-resolution)
- [Scoped access](03-workspaces-privacy-sync.md#one-way-links)
- [CLI](06-agents-extensions.md#proposed-cli-schema-v1--product-v01-g1)
- [Q1–Q3 verification](08-delivery-verification.md#acceptance-register)
