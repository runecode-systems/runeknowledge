# Workspaces, sharing and synchronization

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 03

Access invariant. A developer may annotate a shared design privately. The annotation, its title, existence, backlink, count and embeddings remain inside the private collection. Creating the link must leave the team document, server indexes, notifications and activity feed unchanged.

## v0.1 workspace organization and privacy

Multiple local Workspaces can each present multiple Notebooks with nested folders. A collection owns each file and the access boundary. A Notebook groups related notes within one collection and inherits its audience. A Workspace mounts authorized collections as a view. A subtree that needs a separate audience is modeled as a distinct collection. Show the destination and audience before capture or an agent write. The same collection may be mounted in more than one view without duplicating data.

v0.1 supports private and shareable-designated collections on the local machine, explicit scoped identities for access checks and private references to authorized shareable notes. It does not require a team account, network service, production permissions administration, live collaborative editing or synchronization. Later deployment designs below remain roadmap candidates.

One-way private link. The private source owns the link even when the destination is shareable. The author may see both the destination and their own backlink in a combined authorized view. A shared-only viewer or team-scoped agent must see precisely the same source results, counts, titles, snippets, previews, link suggestions, exports and graph degrees whether the private link exists or not. Restrict before computation and retrieval. Private data is never transmitted automatically.

Qualification. Run the privacy case locally using separate scoped identities and separately permissioned fixture roots, with the same shared-designated content and independent private notes. Compare search, links, backlinks, tags, counts, snippets, exports and headless CLI output before and after private linking and a target rename. Deny shared-to-personal links by default. App-level checks do not authorize a process with unrestricted filesystem access. OS permissions apply. Optional application-managed encryption is outside v0.1 and a post-v1.0 candidate.

## Workspace model

An identity is a human, agent or service principal. Organizations manage memberships, groups and policies. A workspace combines authorized collections into a single view. A collection owns its files, permissions, indexing scope, synchronization method and retention policy. Folders organize content inside that boundary.

For example, an Engineering Workspace mounts My Notes, Team Architecture, Platform Operations and Project Alpha. Each developer has a separate My Notes collection. Team Architecture may also appear in another authorized workspace. Mount by collection ID without duplicating data or widening access. Keep employment, personal and unrelated client contexts isolated by default.

A folder requiring different sharing becomes a separately mounted collection at the same visible location. Preview references, attachments, ownership, effective audience and revision history first. Stage a new collection, verify it under a second identity and switch the mount only after success. Do not expose siblings, parent files or private Git history.

## Notebook organization and audience

- **Notebook.** A named group of related notes in one collection. Use it to open, write, browse and search those notes together. A Notebook inherits its collection’s access rules and any narrower artifact restrictions. The collection remains the unit of ownership, synchronization and retention.
- **Workspace.** A view across the collections available to the current identity. Adding a collection to a Workspace changes navigation. It grants no additional access. Show the collection and audience when two Notebooks share a name.
- **Proposed first implementation.** Open a collection root as its default Notebook. Let users open a folder as a named Notebook without moving files or requiring a second index. Validate the mapping in [P4 and the Notebook trial](09-research-prototypes.md#p4-original-files-and-recognition) before introducing any additional metadata.
- **Example.** The Engineering Workspace contains a private Design Reviews Notebook in My Notes and a shared Decisions Notebook in Team Architecture. Publish only the approved paragraph and permitted evidence to Decisions. Keep the draft, original recording and private links in My Notes. To give a Notebook a different audience, use the [reviewed collection promotion flow](#workspace-model).

## Proposed baseline roles

| Role | Permitted actions within an authorized collection |
| --- | --- |
| Reader | View allowed revisions, query and follow authorized links. Export only if policy allows. |
| Contributor | Reader rights plus create and edit own drafts, propose changes and submit for review. |
| Editor | Edit shared content, resolve content conflicts and publish where policy permits. |
| Maintainer | Editor rights plus review protected changes and manage delegated membership within explicit limits. |
| Owner | Manage policy, roles, retention and transfers. Ownership grants no access to unrelated personal collections. |

Compute effective access from current identity, collection membership, group grants, artifact restrictions, session scope and operation. An agent also needs an explicit capability grant. A narrower policy wins. Default to denial when a required grant is missing. Recheck at retrieval, download, export, queued delivery and final commit.

## One-way links

| Origin and destination | Rule |
| --- | --- |
| Private to authorized team note | Write the relationship only in private storage. Resolve locally when possible. |
| Private to private | Allow inside the current trust boundary. Cross-client access requires a deliberate policy change. |
| Team to same team | Allow when readable by the intended audience and the author can edit the source. |
| Team to another team | Check both policies and destination audience. Block disclosure of restricted titles or paths. |
| Shared to personal | Block by default. Offer publication of an explicitly reviewed copy. |

The source owns the relationship. Derive backlinks from the viewer’s authorized sources. The owner may see a private annotation while reading a shared page through a combined local view. Shared-only views, team agents and coworkers must see identical results whether the private link exists or not.

Apply the rule before computing graph degrees, counts, previews, unlinked mentions, typeahead, facets, search snippets, semantic scores and exports. Do not send a private graph or draft to a team server to calculate a filtered answer. An authorized remote target fetch may reveal that a user accessed the target. Omit the originating private title, path, reference and surrounding context.

## Publishing private work

Offer publish copy, selected blocks, sanitized draft, submit for review and explicit move. Default to a copy with a new destination ID and a fresh history. Preview the exact output and audience. Inspect embeds, hidden metadata, file paths, transcripts, dynamic queries, backlinks, original attachments and derived summaries for disclosure.

Freeze the reviewed source revision, destination and audience. A changed source, changed policy or widened audience invalidates approval. Revalidate each attachment, copy only approved content and record the destination revision. Keep the private mapping on the private side. Never publish a private revision history or a reverse pointer by accident.

For moves, confirm the destination’s readability and expected hashes before any explicit source removal. A failed publish leaves the private original recoverable. Redacting the visible text alone cannot sanitize an attached recording or original document.

## Synchronization contract

Choose one active writer per working copy. Support private Git or existing filesystem sync for portable collections. Use separately permissioned repositories or roots. Git snapshots of a server-managed collection are one-way backups. Never rely on ignore rules as an access boundary. Keep large recordings in appropriately protected object storage or evaluate Git LFS if every receiving client can restore the bytes.

### Proposed server protocol

- **Push.** Queue durable operations with collection, unique operation ID, expected base, new revision, digest and referenced assets. Upload missing bytes to restricted staging. Verify integrity and current rights. Commit the manifest, revision pointer and change sequence together in PostgreSQL after the required bytes exist. Replays with the same identity and payload return the earlier outcome. Reject a reused ID with different content.
- **Pull.** Use a collection-specific opaque cursor tied to an authorization generation. Apply each page idempotently. Persist progress after durable application. A gap or expired cursor triggers a fresh authorized manifest comparison. Back off transient errors with jitter. Display pending, offline, denied, conflict and paused states separately.
- **Conflicts.** If the base diverges, save both versions. Offer a three-way text comparison where a common ancestor exists. Select or reconcile ink revisions explicitly. Keep prior transcript corrections. For delete versus edit, preserve the edit in recovery and keep the tombstone until reconciled. Never pick a winner by wall-clock time.
- **Deletion.** Propagate an authorized tombstone so an older device cannot recreate deleted content by resyncing. Compact only after the retention window and replica policy permit it. Require a fresh snapshot from obsolete clients. Purge scoped indexes, embeddings and previews with the underlying access change.

## Revocation and offline limits

The server rejects further reads, writes, subscriptions and download requests after revocation. Invalidate cached grants, signed links where supported and notification subscriptions. On a connected client, remove revoked content from active views and indexes, stop queued exports and quarantine unsynced work under policy. Keep private annotations, with their target marked unavailable.

Offline devices cannot learn about revocation instantly. Organizations must choose whether local replicas are allowed and how long offline grants last. Deny offline access after expiry until reauthorization. Previously exported plaintext, backups and screenshots cannot be recalled. Use a server-only policy when that exposure is unacceptable. Encryption and key custody require a separate threat-model review before such guarantees are made.

## Release test S1

Production collaboration qualification (post-v0.1). Use two independent accounts with access to one shared architecture note and distinct private roots. Record the second account’s baseline graph, counts, feeds and results. Create a private link as the first account, rename the shared note, then sync both clients. Only the author sees the private relationship. Compare server records and second-account outputs against a control run containing the same rename.

Revoke the first account, retry a queued update, follow its old link and reconnect an offline replica. Require rejection, removal of cached access on reconciliation and preservation of personal text. Repeat through the CLI, a team-scoped agent and a plugin. See [query isolation](05-search-relationships.md#database-isolation-and-tests) and [agent permissions](06-agents-extensions.md#agent-scopes-g2).

## Related contracts

- [Query isolation](05-search-relationships.md#database-isolation-and-tests)
- [Agent scopes](06-agents-extensions.md#agent-scopes-g2)
- [S1–S2 verification](08-delivery-verification.md#acceptance-register)
