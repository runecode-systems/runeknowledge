# Desktop draft recovery

Use a disposable copy of the fictional [example Notebook](../../examples/).
Open a listed note in RuneKnowledge and record its original bytes.

1. Edit the Markdown, commit an IME composition, then use Undo and Redo.
   Wait for **Local recovery copy is up to date**. Check that the note on
   disk still has its original bytes. Quit and reopen RuneKnowledge.
2. Select the same Notebook and note. The reader shows the canonical note
   with **Recover draft** and **Discard saved draft**. Choose **Recover draft**.
   Confirm the last acknowledged Markdown opens in the editor. Confirm the
   on-disk bytes only change after **Save**. After Save and refresh, reopen
   the note and confirm the recovery offer is gone.
3. Repeat the edit and quit. Modify the same note externally before reopening.
   Choose **Review both versions** and verify that the draft and current on-disk
   source are available for comparison. Save is disabled. Discard the draft
   and verify the external change remains.
4. Leave an acknowledged draft, quit, and open a separate copy of the
   Notebook at the same path after moving the original aside. Confirm the
   replacement offers no draft. Restore the original directory and confirm
   that its draft is offered again.

RuneKnowledge stores the original Markdown and the latest acknowledged
draft as plain text within its private, versioned database under the
OS app-local data directory in `draft-recovery`. The directory uses mode
0700 and its files use 0600. This data lives outside the Notebook and its
index. The store is capped at 64 drafts, 2 MiB per entry including the
original and draft, and 16 MiB total. History and selection are session
state. Recovery needs a supported local filesystem that reports file birth
times. Filesystem backups may retain earlier copies of recovery data.

## Save status and comparison

Use a fresh disposable Notebook and note the platform, filesystem and test
revision for each run.

- Open two notes in a split, including same-named notes in folders with and
  without a trailing space. Edit one and leave the other untouched. Expect
  **Unsaved** even after the local recovery copy is acknowledged, and **Saved**
  on the other note. Press Cmd+S on macOS or Ctrl+S on Linux in the edited pane.
  Check that its status goes through **Saving** and its file alone changes.
- With a fixture that returns `draft_busy` for all four automatic attempts,
  expect **Retry local draft** beside the busy message for the affected note.
  Release the fixture's Busy response and click Retry without typing again.
  While the reply is held, expect **Saving local recovery copy…** and verify
  normal quit leaves the editor open. After acknowledgement, expect **Local
  recovery copy is up to date** and **Unsaved**. Quit and recover the exact
  draft, then verify the Markdown file still has its original bytes. Repeat
  with a conflicting or missing reply and verify Retry is unavailable.
- In an external editor, change the file beneath an open RuneKnowledge draft.
  Return to the window, switch away and back, or choose **Check for outside changes**. Expect **Saving
  paused**, with current Markdown beside the unsaved draft. Repeat with a
  same-byte file replacement, a deleted file, and an unsafe replacement.
  Verify no Save can overwrite, follow or recreate the changed target. Use
  **Refresh comparison** after another change and check what can be verified.
- Check BOM, CRLF, mixed endings in the outside version, tabs, combining
  characters, emoji, trailing whitespace and a missing final newline. Use each
  explicit Copy button. If clipboard access is denied, use Tab to reach the
  source, select it and use the platform Copy shortcut. Check the column order
  in a narrow pane and verify focus stays in the pane that owns the comparison.
- Delay a comparison while switching tabs, closing a split, or replacing the
  Notebook. Confirm the prior reply cannot change the visible note, reveal
  its text or move focus. Reopen the original path to check fresh verification.
  Switch tabs during a local draft comparison refresh, then try normal quit.
  With the same checkpoint token, quit should validate the refreshed revision.
  With a replaced checkpoint, quit should leave the open draft available.
- Use an acknowledged local copy to exercise crash/restart and clean quit as
  separate cases. An unacknowledged copy or failed close validation must leave
  the editor available on a normal quit. A missing or unsafe canonical path
  can prevent comparison or normal close validation until it can be verified.
- With seeded synthetic publication evidence, confirm an ambiguous operation
  produces only scoped metadata and blocks manual Save for its note, including
  direct IPC. With prepared, exchanged or superseded evidence, review the
  exact retained Markdown and verify that a replacement pauses Save while a
  verified unchanged Save succeeds. Replace or remove a paused editor's
  acknowledged checkpoint from another instance, then confirm that normal
  quit leaves the draft open. Copy the draft, choose **Abandon local draft**,
  and confirm to discard the open copy. Check that the original Markdown
  and any durable recovery evidence are preserved. Repeat when checkpoint
  storage fails, and verify that a healthy second note still saves and quit works.
  Repeat with an unreadable checkpoint
  database and a verifiable publication directory, then with an unverifiable
  publication directory. Expect manual Save to succeed in the first case and
  pause in the second. Check the evidence inventory for changes.

The publication cases require seeded fixtures. Standard desktop editing uses
explicit manual Save and local draft checkpoints.
