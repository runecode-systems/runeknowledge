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
