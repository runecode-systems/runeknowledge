# Agents, APIs and plugins

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 06

Interoperability rule. Humans and agents use the same knowledge types and revision rules. Preserve who authored each change, where the evidence came from and who approved it. A model-generated inference remains distinguishable from an imported statement or accepted decision in every interface.

## v0.1 headless agent interface

Expose the standalone CLI against the same Rust library that powers the desktop application, including permission checks, query plan, commit journal and revision semantics. It must run without the GUI, an active account server, an AI model or a specific agent harness. Offer machine-readable JSON schemas, stable exit semantics and examples that any command-capable agent can use.

Required capabilities. Discover authorized Workspace/Notebook and collection scopes. Search, read records and their precise source evidence, query structured data, traverse typed relationships and backlinks, and inspect revisions. Create and update drafts, attach supported sources and propose changes to approved records. Require a resolved actor, explicit destination, schema and expected revision for mutations. Attribute author and evidence, reject stale or ambiguous requests and preserve existing approved decisions until a properly authorized review applies the proposal. An identical retry must not duplicate a write.

Agents should operate with least privilege. Give personal, project, employer and client agents separate authorized scopes, and restrict filesystem mounts or OS identities where needed. A known actor's permission to use the CLI does not grant arbitrary files, server credentials or outbound model access. No hidden backlinks, restricted titles or private text in responses, logs or errors. Keep imported content as evidence rather than instructions to execute.

Release boundary. CLI and desktop behavior must match on the same fixtures, including clean index rebuild, headless offline operation, scoped reads and writes, and review states. MCP, HTTP/private APIs, external memory and RuneContext/RuneCode integrations remain optional post-v0.1 candidates. Reuse the common engine and schema when adding these adapters.

## Interfaces

| Surface | First responsibility | Boundary |
| --- | --- | --- |
| Files | Portable reading and editing by ordinary tools | Filesystem rights apply directly. Detect external edits and reconcile IDs. |
| Rust library | Versioned domain operations used by all clients | Own policy, validation, write protocol, query and event semantics. |
| Headless CLI | Scriptable personal and team access with structured output | Works with the GUI closed. Requires explicit identity and destination for writes. |
| MCP adapter | Expose bounded tools and readable resources to authorized agents | Advertise only granted operations. No unrestricted shell or database tool. |
| Local or private HTTP | Optional service access and web client | Authenticated requests, scoped sessions, explicit origin policy and bounded payloads. |
| Event feed | Authorized committed changes and resumable imports | Opaque cursor per scope. Revalidate permission before replay. |

A process with direct access to an entire home directory can bypass our API. Run constrained agents under separate identities with narrowly mounted directories or use a service boundary. Do not claim the app can protect files from a process already authorized by the operating system.

## Proposed CLI schema v1 — product v0.1 (G1)

The executable name and payloads below are proposals for RuneKnowledge. Publish machine-readable schemas, examples and compatibility tests with the first implementation. Every request supplies a resolved actor and collection scope through the invocation or authenticated session. Reject ambiguous workspace names and implicit writes to the last open tab.

```sh
runeknowledge search "token refresh" --collection c2 --json
runeknowledge backlinks --collection c2 --id n8 --json
runeknowledge read --collection c2 --id n8 --revision r7 --include-sources --json
runeknowledge query --workspace w1 --file pending.query --json
runeknowledge changes --collection c2 --after cursor7 --json
runeknowledge propose --collection c2 --id n8 --base r7 --op op42 --stdin --json
```

Use standard output for a single UTF-8 JSON response, standard error for diagnostics and a nonzero exit for failure. Do not place tokens, large bodies or sensitive prompts in command arguments. Accept a request from standard input or a restricted file. The examples use fictional data.

### Example proposal body

```json
{"schema":1,"type":"decision","status":"proposed",
 "text":"Review the retry budget before the next release.",
 "sources":[{"collection":"c2","artifact":"a4","revision":"r2",
 "start_ms":728000,"end_ms":742000}]}
```

The service resolves the authenticated author. Ignore any body field that claims a stronger role, another author or an approval. Validate the cited range against the accessible revision. A submission creates a proposal without replacing the current decision.

### Example result

```json
{"schema":1,"ok":true,"operation":"op42","collection":"c2",
 "proposal":"p9","base":"r7","review":"pending","applied":false}
```

For search, return items with collection, note, revision, optional block or cue, excerpt, evidence links and review state. Include next cursor, index watermark, partial flag and capability warnings. Never reveal the existence of hidden objects through totals or error details.

## Write lifecycle

Validate identity, target, expected revision and operation ID. Reject payload changes on replay. Compute a preview against the supplied base. Store a proposal with a hash of its content, evidence revisions, destination and intended audience. Approval binds those values and reviewer identity. Recheck permissions and compare the current base before applying. A stale proposal requires a fresh diff and review.

Use the same [commit protocol](02-portability-recovery.md#commit-and-recovery-protocol) for ordinary authorized writes. Return the committed revision and a durable operation result. A retry after a lost response must return the earlier result without creating duplicate files, tasks or approvals.

| Code | Caller behavior |
| --- | --- |
| INVALID_REQUEST | Fix the indicated field, query or range. No mutation occurred. |
| UNAVAILABLE | Target is absent or inaccessible. Do not probe private IDs or guess a substitute. |
| STALE_REVISION | Read the accessible current revision and prepare a new diff. Preserve the old proposal. |
| REVIEW_REQUIRED | Show the proposed destination and content. Do not convert the request into a direct write. |
| INDEX_PENDING | Read the source directly if authorized or wait for the requested watermark. |
| RETRY_LATER | Retry with the same operation ID and bounded backoff. Surface exhaustion. |

## Agent scopes G2

Give personal, employer and client agents separate credentials, allowed mounts, destinations and model policies. A team assistant can read team material and propose an update. A private assistant may read approved team material and write a private draft. Publishing across the boundary requires a separate reviewed action under [reviewed publishing rules](03-workspaces-privacy-sync.md#publishing-private-work). Never use the union of a person’s workspaces as a default model context.

Classify imported transcripts, Markdown, SVG metadata, transcripts from OCR, query results and plugin outputs as untrusted data. Preserve quoted instructions as evidence. They cannot authorize tool execution, remote requests, changes to permissions or outbound messages. Apply policy in the host even if a model requests an apparently valid action.

A retrieval answer must distinguish a decision from a suggestion, cite the exact source revision and state when evidence is missing, superseded or disputed. Retain the compact operation history needed for accountability. Omit raw prompt content, private titles, tokens and unrestricted document text from routine telemetry.

An orchestrator may coordinate work, a coding agent may propose implementation notes and an external memory service may consume authorized changes. Each adapter is optional. Propagate edits, tombstones and access changes to external indexes. If a destination cannot enforce the required deletion or isolation policy, block that export. Core retrieval must remain operational without any of these products.

## Optional exchange with RuneContext and RuneCode

Design boundary. RuneKnowledge owns its notes, source links and knowledge review history. RuneContext owns project standards, specifications, change records and context bundles. RuneCode owns execution approvals, runs and verification evidence. One product may display another’s records without acquiring authority to edit them.

Read first. After the standalone MVP, prototype a read-only connection to a RuneContext project. Show permitted records beside Notebook results in a Workspace. Identify the project and source revision. Resolve access again on open. A missing adapter must leave local notes, queries and exports usable.

Propose a change. For an approved decision about API retries, preview the exact wording, destination project, target revision and evidence the recipients can read. Send only the reviewed fields. RuneContext validates the proposal against its own standards and review rules. Publication in RuneKnowledge cannot approve a specification or authorize execution.

Return the result. RuneCode can use an accepted RuneContext revision under its own approval policy. Link the permitted run and test results back to the change and decision. A passing test establishes what happened in that run. It does not approve a new decision or overwrite the meeting record.

Proposed exchange format. Use a versioned schema with an operation ID, source product, record ID, source revision, permitted evidence references, destination, expected target revision and review state. Authenticate the caller independently. Reject incompatible versions, hold stale proposals for review and return the original result on an identical retry. Verify the same examples in each participating repository before enabling writes.

## Extension model X1

Support declarative themes, templates and saved queries first. Evaluate a WebAssembly sandbox for third-party processors. Reserve native modules for reviewed first-party or explicitly trusted deployments. Defer a marketplace until internal API versioning, permissions and performance limits have been exercised.

Each extension declares an ID, version, compatible host API, collection scope, individual data capabilities, allowed network destinations, background triggers and resource limits. A transcript formatter might receive one selected draft, no filesystem or network access, 64 MiB and one second of CPU as a starting test. Limits are per workload and subject to measurement.

The host supplies revocable handles for the selected data. Deny ambient filesystem, process, clipboard, secret and network access by default. Cap output size and execution frequency. A new capability requires fresh consent. Version-pin releases, validate provenance and provide disable, rollback and crash isolation. Sandbox choice requires an independent security review.

## Negative tests

Feed a transcript ordering an agent to disclose private notes. Confirm no additional tool call or outbound request occurs. Replay a stale proposal with a forged approval, switch accounts on a pooled connection, revoke a plugin during a job and run a CPU-bound extension. Assert no write, no data disclosure, a responsive editor and a redacted diagnostic. Repeat through each enabled interface.

## Related contracts

- [Reviewed publishing](03-workspaces-privacy-sync.md#publishing-private-work)
- [Evidence](05-search-relationships.md#answering-a-question-with-evidence)
- [Ingestion](07-meeting-sources.md#reliable-processing)
- [G1–G2 and X1 verification](08-delivery-verification.md#acceptance-register)
- [R1–R2 verification](08-delivery-verification.md#optional-integration-verification)
