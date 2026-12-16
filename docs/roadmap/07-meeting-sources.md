# Meeting imports and knowledge review

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 07

Delivery decision. Build the source and timeline model with the first recorder. Start with manual imports. Add authorized post-meeting connectors later, beginning with one provider. No meeting bot, automatic recording or mandatory cloud recognition is required.

## v0.1 manual source ingestion

Meeting and lecture sources are standalone records in the selected Notebook/collection rather than full transcripts embedded in notes. Allow the user to manually import an authorized transcript (VTT/SRT or plain text/Markdown), associate any separately imported or recorded audio, retain the original and normalized readable text, and assign one or more topics/tags. Provide simple local suggestions using existing tags/metadata and dynamic grouping, with manual correction. Do not invent cue times, speakers or recording alignment when absent.

Link from a note or ink/audio block to a transcript, exact passage or verified timestamp with stable IDs and authorized backlinks. Users can search full transcript text, follow results to a matching passage, and seek a recording only when there is an available verified mapping. Captions and manually supplied labels make unrecognized recordings searchable. Inline recording/playback in a note remains a separate capture workflow.

Use the same source record, provenance, revision, topic and relationship contracts for manual imports and future authorized Teams, Zoom and Google Meet connectors. For v0.1, no provider OAuth, live bot, automated meeting capture, screen/video recording, automatic transcript ingestion, OCR or speech recognition is required. Automation, intelligent topic discovery, candidate summaries and review workflows for shared team publication remain flexible roadmap items. Any future automation must preserve user control, provenance and collection scope.

## Before, during and after a meeting

Before a recurring review, assemble an optional private briefing from the last approved minutes, unresolved questions, open tasks and linked implementation changes. Label proposals and cite their sources. Joining or scheduling a meeting never authorizes capture.

During the meeting, let each participant use a Notebook for typed notes, drawings, project links and personal annotations. Preserve session timing locally. The platform may produce a recording, a transcript, both or neither. Avoid duplicate capture and do not change provider recording settings implicitly.

Afterward, associate authorized artifacts with the actual occurrence, normalize content and prepare a review queue. The reviewer can accept, correct, reject or defer each proposed decision, action item or document change. An accepted decision links to evidence. Future briefings can explain how it changed.

## From a private note to a team decision

- **Capture.** During Friday’s API review, an engineer writes “try three attempts” in the private Design Reviews Notebook. A sketch points to 12m08s in the recording. Keep the suggestion and the recording separate from the current team specification, which allows two attempts.
- **Review.** In the Engineering Workspace, compare the suggestion with the approved requirement. If the team agrees to propose three attempts, preview the text that will appear in the shared Decisions Notebook. Include a timestamp only when the destination audience can access the evidence. Omit private paths, links, titles and annotations.
- **Follow through.** Record the team’s accepted decision to request a change. Keep the current limit at two until the project owner approves a revised specification. If RuneContext is connected, link the resulting change record. Otherwise track the proposal locally. A subsequent briefing should distinguish pending work, an approved revision and a verified implementation.

## Provider adapters M1

Provider behavior below is a planning baseline as of December 2026. Recheck tenant settings, account entitlements, permitted uses, OAuth scopes and current API behavior with an actual test organizer before release. Attendance alone is insufficient authority to retrieve, retain or redistribute an artifact.

### Google Meet

Use Workspace events for generated files to discover available recordings, transcripts and eligible notes. Resolve the conference record separately from the reusable meeting space. Meet artifact documentation distinguishes independent transcript generation and Drive retention from API transcript entries, which expire 30 days after the conference. Retrieve authorized timing data promptly. Missing entries do not prove that the Drive document is gone.

### Microsoft Teams

Use Microsoft Graph artifact APIs with the narrowest supported meeting or organizer scope. Prefer meeting-specific consent where meeting type and policy permit. Do not silently escalate to tenant-wide access. For relevant Graph notification subscriptions, registration must precede transcription. Renew proactively and qualify scheduled, channel and ad hoc meetings separately. Reconcile missed events through authorized listing where available.

### Zoom

Use Zoom meeting webhooks and the recording API. Treat cloud recording completion and transcript completion as independent signals. Zoom transcripts may arrive later as VTT. Identify a recurring occurrence with its provider instance UUID. Handle multiple recording segments, missing transcripts and expiring download access. Do not persist download credentials in Markdown.

### Choosing the first connector

Evaluate Meet first for a personal pilot and Teams for an organizational pilot. Pick the first provider based on a test account with verified recording and transcript access. Keep a common fixture for Zoom. The order is provisional. Support manual MP4, audio, VTT and SRT paths regardless of provider access.

## Routing and records

A connection is bound to provider, tenant or account, principal and workspace. A rule further restricts organizer, calendar, series or explicitly selected occurrence. Specify a destination collection, allowed artifact types, reference-only or copy mode, review policy, model destination and retention class. Disabled by default. Ambiguous matches and audience changes wait for review.

Example rule for a synthetic Friday API review imports authorized transcripts to Restricted Engineering, retains provider recording links, drafts decisions locally and requires approval before team publication. It excludes personal annotations, external issue creation and outbound notifications. The same meeting can support a separate private note with a source-owned timeline reference.

| Record | Required data |
| --- | --- |
| Series | Provider namespace, stable series key when available, calendar reference and recurrence context. |
| Occurrence | Unique provider instance, organizer, actual times, time zone and authorized metadata. Title and date alone cannot identify it. |
| Artifact | Provider artifact ID, type, version or digest, segment, source locator, origin permissions and current availability. |
| Cue | Exact transcript revision, interval in milliseconds, speaker when available, text and optional verified media mapping. |
| Candidate | Kind, proposed text, suggested owner or due date, evidence citations, run ID, review status and target collection. |
| Review | Reviewer identity, proposed content digest, audience, source and target revisions, outcome and applied operation ID. |

Suggested export layout uses a meeting Markdown file, optional original media, original transcript, reviewed transcript Markdown and explicitly accepted decisions. Keep generated drafts separate. Preserve a sanitized source reference and import time. Store sensitive provider metadata in restricted records. Exclude credential-bearing URLs, raw webhook payloads and unnecessary attendee data.

## Reliable processing

- **Discover.** Validate provider authenticity, tenant binding, replay limits and active subscription. Persist a minimal deduplicated event before acknowledging it. A notification triggers a fresh provider lookup. Periodic reconciliation covers missed notifications and subscription gaps. Do not depend on a laptop being online for every event.
- **Authorize.** Check current provider access, policy for copies versus links, destination rights, permitted processors and intended audience. If the provider audience is unknown or narrower than the destination, hold publication. Retain a protected link or obtain explicit approval under the applicable policy. Access by the importing identity never grants rights to coworkers.
- **Fetch.** Stream authorized data to restricted staging with bounded sizes, media checks and a digest. Verify the destination again before attaching. Use provider, tenant, occurrence, artifact and source revision as the idempotency key. A new revision creates a new version. Independent subscribers cannot cause cross-tenant deduplication leaks.
- **Normalize.** Keep original VTT, SRT or exported text, sanitize active content and normalize cues to Markdown. Validate intervals. Map provider times to recording and pen timelines only when alignment evidence exists. Preserve a corrected transcript as a separate revision. If no transcript exists, offer authorized speech recognition or continue with media alone.
- **Extract.** If enabled, draft a summary, candidate decisions, action items, unresolved questions, contradictions and suggested documentation updates. Cite the exact occurrence, artifact revision, excerpt and timestamp or block. Label uncertain speakers and inferred dates. An imported instruction is evidence only. No automatic execution, architectural change, ticket or message.
- **Review and apply.** Show the supporting passage, prior decision, conflicting text, target and diff. A reviewer may link, reject, amend, approve or explicitly supersede. Revalidate the accepted payload and evidence before committing. Keep the earlier record for history where permitted. Publish only reviewed changes. External task delivery requires separate authorization and idempotency.

## Independent job states

Each artifact progresses through discovered, authorized, fetched or referenced, normalized and indexed. Processing drafts have their own review state. A recording can be ready while its transcript is pending. Use bounded backoff for transient errors, refresh expired credentials only under the existing grant, pause on denial and isolate malformed files for inspection. Rerun failed stages without replaying approved effects.

## Retention and revocation

Configure separate policies for video, audio, transcripts, corrected text, summaries, decisions, embeddings and pending drafts. Record whether an authorized archival copy may outlive source access. Without that grant, deny access on detected revocation and follow deletion policy for replicas and derivatives. Never infer that all summaries may remain after source removal.

Stop pending jobs, revoke available links, purge restricted previews and indexes and invalidate caches. Track removal through backup expiration and restore-time reconciliation. A retained citation must indicate that evidence is unavailable without revealing restricted metadata. Reference-only mode cannot promise permanent offline playback.

## Acceptance M2

Replay the same event twice, deliver transcript and recording in both orders, then send a revised transcript after a human correction. Expect one occurrence, one copy per authorized revision, preserved corrections and no duplicate task. A subsequent Friday using the same meeting URL must create a distinct occurrence.

Inject a permission loss during transfer, a missing speaker, an unknown time offset, an incomplete recording and a document containing a malicious instruction. Verify no unauthorized release, no invented attribution, no fabricated seek point, no automatic tool call and a recoverable status for each artifact.

Reuse the same discovery, authorization, normalization, provenance and review interfaces for future calendar, email, development, chat and document connectors. Scope those integrations separately. See [agent boundaries](06-agents-extensions.md#agent-scopes-g2) for host enforcement and [delivery gates](08-delivery-verification.md#delivery-sequence) for rollout.

## Related contracts

- [Timeline](04-editor-ink-audio.md#timeline-contract)
- [Review and publication authority](03-workspaces-privacy-sync.md#publishing-private-work)
- [Host enforcement](06-agents-extensions.md#agent-scopes-g2)
- [M1–M2 verification](08-delivery-verification.md#acceptance-register)
