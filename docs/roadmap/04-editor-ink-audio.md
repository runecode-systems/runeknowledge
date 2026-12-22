# Markdown, handwriting and audio

[Roadmap](overview.md) · [Product scope](00-product-scope.md) · [Delivery and verification](08-delivery-verification.md)

**Design v0.3** · Specification chapter 04

Core workflow. In a RuneKnowledge Notebook, type a paragraph, draw a diagram between paragraphs, link it to an existing design, record an explanation and continue writing offline. Reopen on another device with pen input disabled. The sketch, relative links, recording and approved text must remain useful.

Use the [portable file contract](02-portability-recovery.md#authoritative-data) for every committed artifact and the [source collection’s policy](03-workspaces-privacy-sync.md#one-way-links) for every relationship.

## v0.1 multimodal editing experience

- **Writing quality.** Ship smooth live inline Markdown rendering and an optional raw source view. Start with opening and reading a Notebook, including a selectable Source view and predictable focus. Qualify one shared Rust save before expanding the editor. Include slash commands, keyboard shortcuts, drag-and-drop and clipboard attachments, tabs and split panes, autosave and predictable undo/redo. Keep the reading position, selection and focus when entering an expanded view and returning. Keep input responsive while saving, indexing and recording.
- **Markdown-first workflow.** Insert or reopen an editable ink block at an explicit text anchor. Provide three states: a collapsed indicator of attached content, a rendered inline preview with an edit/open action, and a full-page drawing or handwriting surface. A user can begin in the preview, expand for room, save and return to the same inline location. During review, collapse all ink blocks or expand individually without changing the source content. Allow full-page ink creation even when there is no typed text.
- **Handwriting-first workflow.** Open a full-page writing/drawing canvas as the note's presentation. Insert a Markdown card and collapse it to an indicator, preview it or expand it into the editor. Include basic card positioning and resizing on the canvas, plus a readable fallback order. Both directions use the same note identity, content blocks, Markdown text, anchors, revision history, source-owned references and save/recovery operations. Inline and full-page presentations of ink and audio use the same block, anchor, revision and portable SVG or audio original. Do not duplicate storage paths. View-specific text and pen interactions remain distinct. More sophisticated spatial layouts, layering and automatic layout conversion remain later candidates.
- **Inline audio.** Add a recorded or imported clip at an explicit anchor within either note mode. Show an indicator or compact playback preview, with an expanded player for seeking and review. Keep the original audio bytes and exact revision, optionally referencing a verified range of a longer recording so linking does not require duplicating its bytes. Preserve timing context, show active recording and recovery status and restore the original anchor after focus changes.
- **Standalone transcripts.** A meeting or lecture transcript is a searchable source document, imported manually in the MVP. Support original VTT/SRT and plain text/Markdown where available. Keep cue times, speakers and recording alignment only when present and verified. Allow a direct link to the full source or exact passage/cue, with authorized backlinks. Keep complete transcripts outside the inline note body by default. Allow manual topics and tags, basic local suggestions and dynamic grouping across Markdown, ink, audio and transcript records. A user can confirm, edit or override suggestions. Unrecognized handwriting and audio are searchable via captions, tags and available text. OCR, speech recognition, automatic recording/transcript import and semantic topic discovery remain after v0.1.

## Editing Markdown

Support source editing and a rendered editing view of the same file. Preserve headings, lists, tasks, links, tables, fenced code, images, relative attachments and unfamiliar constructs. Avoid rewriting untouched spans during save. Allow text before, after and between ink and audio blocks. Provide shortcuts and command-palette actions alongside visible controls.

The current collection, destination, save state and active tool must be legible in split panes. A text undo affects the text transaction. Ink undo and redo affect the active ink session. Cancel restores the prior committed ink without rolling back unrelated typing. Reopening a note starts in a readable state.

## Writing in a Notebook

New note. In the Engineering Workspace, open the private Design Reviews Notebook and create “API review.” Show the destination and audience before the first stroke. A user with one local collection can start writing immediately, without setting up a team or a second storage location.

Follow the evidence. Sketch a state diagram while recording. Select the sketch to replay the explanation, then follow a link to the shared design. Returning to the Notebook restores the original note and position. Keep the sketch, audio and private link in the source collection even if a shared pane has focus.

## Ink I1

| Interaction | Observable behavior |
| --- | --- |
| Insert or reopen | Start a bounded writing surface at a deliberate anchor. Preserve the note, block, base revision and viewport. |
| Write | Render immediately. Retain small lettering, punctuation and corners. Capture pressure where available, use consistent fallback width and treat tilt as optional. |
| Rest a palm | Pen-only mode accepts no finger or palm marks. Preserve ordinary navigation outside the active surface. Offer separate explicit mouse or touch drawing modes. |
| Edit | Visible pen, whole-stroke eraser, undo, redo, save and cancel. Map a reliable barrel switch or eraser end without removing the onscreen controls. |
| Zoom or rotate | Store geometry in document coordinates with a stable viewBox. Preserve aspect ratio and pen position across DPI and orientation changes. |
| Interrupt | On cancellation, lost pointer capture, sleep or rotation, close the active stroke without inventing a connecting line. Preserve a recoverable draft and disclose interruption. |
| Commit | Write a distinct SVG revision before switching the Markdown reference. Confirm the originating anchor even when focus has changed. |

### Stylus button configuration

Keep the initial Settings → Ink experience small. Detect each independently reported programmable side switch by pressing and releasing once in hover, then once with the tip held against the test area. When one switch qualifies, offer **Save one button**; checking a distinct second switch is optional. Assign **Tap** and **Hold** from simple action selectors after detection, not by requiring the user to demonstrate each gesture. On the one-switch setup, default Tap to Toggle Pen / Highlighter and Hold to Open tool and color palette. Retain the native eraser switch or eraser end and the visible controls. Preserve the selected actions by verified switch identity; qualify persistence and safe reactivation after restart before claiming transparent continuity across sessions.

### Advanced stylus gestures (later candidate)

Once the basic interaction and persistence are reliable, expose an optional **Advanced** section rather than making detection more complicated. Let power users manage multiple named shortcuts for supported RuneKnowledge commands and bind each to a distinguishable gesture. Explore double-tap, sequences of short presses and holds, and combinations of two independently detected switches, especially hover-only sequences that can invoke commands without drawing. Do not assume every pen or platform reports all of those events. Unsupported or ambiguous gestures must remain unavailable with a useful explanation; native erase and ordinary writing must continue working.

Use a simple gesture recorder and a human-readable summary, with an explicit preview, conflict warning, reset and remove controls. Never silently replace a binding or execute a command while learning a gesture. Prefer responsive one-press behavior; avoid adding delay to normal Tap or Hold merely to recognize an advanced sequence. A Hold must not also trigger Tap on release. Cancel or lose proximity/focus without replaying an action; keep commands scoped to the owning Ink panel, including split notes. Initial command bindings should use a supported in-app action list, not arbitrary shell commands or hidden system shortcuts. Preserve accessible onscreen and keyboard equivalents, pressure fidelity and platform-independent drawing logic.

These are future UX candidates, not features implemented or promised for a particular release. Qualify supported gesture combinations on representative touchscreen pens and screenless tablets, with the platform input adapter responsible for capability reporting.

## SVG interoperability

Produce a self-contained image with rendered vector paths. Store only bounded optional metadata needed to edit stroke groups, pressure or timing. A standard viewer must show the drawing without external resources. With unknown or missing editing metadata, show a safe static view and offer editing a new copy. Never reconstruct and overwrite the original silently.

Treat imported SVG as untrusted. Disable scripts, foreign active content and external fetches. Bound bytes, nesting and geometry complexity. Use an isolated static renderer or a safe fallback if content cannot be rendered. Keep the original bytes accessible through policy-governed export. Retain earlier revisions in a history view and identify which one is displayed.

## Linking without leaving the pen I2

Visible Link action. Open recent allowed notes immediately. Support search and show path or collection for duplicates. Selection must work with only the pen. Capture the originating block or adjacent text anchor. Verify the target ID and current location before writing a normal link. A rename may resolve by ID. If the target or anchor cannot be verified, leave the note unchanged and describe recovery.

Handwritten shortcut. In an opt-in strip or gesture mode, recognize `[[` locally. Both entry points invoke the same picker. Outside the mode the marks remain ink. Preserve ambiguous strokes. Never select a destination from recognition alone. Cancel, Escape or outside tap writes nothing. Restore pen focus, tool, zoom and scroll position.

Acceptance. On representative pen hardware, at least 18 of 20 intentional gestures open the picker. Allow at most one accidental opening during two normal handwritten pages. Require zero unsolicited links and target picker visibility within 150 ms of recognition. Record missed gestures and latency separately. A failed gesture test never removes the explicit control.

## Handwriting recognition I3

Off by default. Writing, reading, saving, syncing and linking must work with no recognition provider or outbound OCR traffic. Captions, tags and manually typed summaries can make ink discoverable. Never imply that unprocessed strokes are text-searchable.

On request, submit just the selected committed revision to the configured local, self-hosted or explicitly authorized remote service. Exclude paths, unrelated metadata and neighboring content. Keep raw input and returned text out of routine logs. Require an explicit retention policy for any provider. Background jobs require separate opt-in.

Display queued, running, failed, draft ready, superseded and accepted states. Key results by source revision and processing run. Treat results as literal text for review. They cannot create links, invoke commands or edit other documents. A late response remains a separate draft. Do not overwrite a human correction or attach output to newer ink.

Save approved text as editable Markdown tied to the exact SVG revision. Index the corrected file using ordinary search and label stale derivatives when the current ink changes. Before enabling background OCR, test one normal and one rushed page with numbers, bullets, technical terms and a labeled sketch. Recover at least four of five preselected meaningful terms on each page. Correction must take less time than typing a useful summary.

## Audio and synchronized notes A1

Insert a recorder at the current anchor or import an authorized audio file. Show input, elapsed time, pause, resume, stop, discard and recovery states. Obtain microphone permission before recording. If denied, retain all text and offer import. Never begin recording silently. Show an unmistakable active indicator even after switching notes.

Write recoverable chunks and a durable recording manifest. On interruption, validate the last complete segment, expose any gap and offer recovery. Finalize a playable original before publishing its link. Preserve imported bytes. Derive waveforms, previews and alternate encodings separately. Support seeking, bookmarks, speed control and keyboard playback.

### Timeline contract

Store media offsets as integer milliseconds relative to the identified media revision. Capture typed edit events and stroke groups against a monotonic session clock. Maintain explicit intervals mapping session time to media time for each resume or restart.

For a 30-second pause beginning at session second 60, a stroke at session second 105 maps to media second 75. A stroke in the pause has no corresponding audio.

For provider recordings, align with verified anchors and segment boundaries. Flag uncertain offsets and allow manual alignment instead of fabricating precise timestamps. Selecting a sketch or transcript cue seeks to the supported interval. Scrubbing can highlight corresponding blocks without altering them. Store personal timeline links only in the private collection.

## Transcripts and review

Accept VTT and SRT imports with their original files and permit manual plain text/Markdown transcript import. Preserve cue ranges, speaker labels where available, uncertainty and manual corrections. Search results jump to the matching passage and to a supporting audio segment only when available and aligned. Text remains searchable if playback is unavailable. Optional speech and speaker recognition follow the opt-in, revision and review model as later features. See [manual transcript import and provider ingestion](07-meeting-sources.md#v01-manual-source-ingestion).

## Release boundary

v0.1 requires both Markdown-first and full-page handwriting-first notes, with inline collapsed, preview and expanded states, basic Markdown card placement and resizing, basic inline audio, standalone manual transcript import, explicit links, safe saves and clean-device reading. Qualify the handwritten shortcut separately without gating the visible link control. Defer region-level OCR highlighting, handwritten search fields, links over SVG regions, automatic speaker recognition, advanced canvas layouts and PDF annotation. Each new feature must preserve the fallback reading path.

## Related contracts

- [Portable format](02-portability-recovery.md#proposed-portable-format-v1)
- [Transcript ingestion](07-meeting-sources.md#v01-manual-source-ingestion)
- [Search and tagging](05-search-relationships.md#v01-search-topics-and-connected-knowledge)
- [I1–I3 and A1 verification](08-delivery-verification.md#acceptance-register)
