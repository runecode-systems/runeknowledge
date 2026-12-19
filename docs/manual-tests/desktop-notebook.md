# Desktop Notebook smoke test

Build with the [desktop setup instructions](../../desktop/README.md#prerequisites-for-a-verification-run).
Run offline on each platform using disposable fictional copies. From the
repository root, prepare the fixtures and print the expected order.

```sh
trial=$(mktemp -d)
trial=$(cd "$trial" && pwd -P)
cp -R examples "$trial/Notebook"
mkdir "$trial/Empty" "$trial/Partial"
printf '\377' > "$trial/Partial/Bad.md"
target/debug/rkn list "$trial/Notebook"
target/debug/rkn read "$trial/Notebook" 'Projects/Atlas/種.md'
```

1. Ask a first-time user to open the existing `Notebook` folder and read the
   seed log. Let them work offline without coaching or naming the controls.
   Record completion, assistance, errors and recovery.
2. Start fresh and use the keyboard. Verify the centered **Open Notebook**
   action has focus. Open `Notebook` and check that the four CLI paths appear
   in order, grouped at the root and under `Projects/Atlas/`. Focus should
   land on the first note without opening it. Open `種.md` with Tab and Enter
   and check the Notebook and folder breadcrumbs and exact filename. Focus
   stays on the note button. Tab to the reading region and to both view
   controls. Toggle them and confirm focus stays on the activated control.
   Compare selectable Source with CLI output and switch quickly between two
   notes. Only the current note should appear.
3. After verifying the four-path baseline, create a long fictional note in
   the disposable copy.

   ```sh
   awk 'BEGIN {
     print "# Lantern survey"
     for (i = 1; i <= 300; i++)
       printf "\nLantern %03d glowed beside the path to the fictional observatory.\n", i
   }' > "$trial/Notebook/Lantern survey.md"
   ```

   Reopen `Notebook`, select `Lantern survey.md` and switch to Source. Scroll
   down, reopen the picker and dismiss it. Verify the list, selection, mode
   and scroll position survive and focus returns to **Open Notebook**.
   Open `Empty` and look for
   **No Markdown notes found** with the old note cleared. Open `Partial`
   and look for **No readable notes found** and a one-entry partial
   inspection warning. Open `Notebook` again and verify its own list returns.
4. Add fixtures to the disposable copy, then reopen it.

   ```sh
   printf '\377' > "$trial/Notebook/Bad.md"
   printf '\357\273\277  <b>種</b>\r\n\tlast line' > "$trial/Notebook/Literal.md"
   touch "$trial/Notebook/Blank.md"
   cat > "$trial/Notebook/Preview.md" <<'MARKDOWN'
   # Reading fixture

   A paragraph with ![example](https://example.test/remote.png).

   - First task
   - Second task

   4. First step
   5. Second step

   > A short quote

   ~~~html
       <img src="https://example.test/code.png">
   ~~~
   MARKDOWN
   ```

   Verify the partial inspection warning and that valid paths still open.
   Verify **Read** shows headings, paragraphs, lists, a quote and literal
   fenced code. The Markdown image and HTML remain inert text. Check
   `Blank.md` shows an empty note with Source available. Inspect Source for
   `Literal.md` and compare the spacing and text with the file. Delete
   `Literal.md` externally, open that path again and verify the note-level
   error and Retry action while the list stays usable.
5. With the folder still selected, rename it and put an empty directory at
   its old path. Clicking an old note should clear the session, show
   **Notebook unavailable**, and focus **Open Notebook**. Where the picker
   allows a fixture folder to be confirmed during a rename or removal,
   confirm a disappearing replacement and verify the previous content is
   cleared and the recovery action receives focus.
6. Create directories with similar names and duplicate note basenames.

   ```sh
   mkdir "$trial/Notes" "$trial/Notes " "$trial/Notebook/Notes" "$trial/Notebook/Notes "
   printf 'selected notebook\n' > "$trial/Notes /Shared.md"
   printf 'sibling notebook\n' > "$trial/Notes/Shared.md"
   printf 'outside the selection\n' > "$trial/Notes/Sibling.md"
   printf 'group with a space\n' > "$trial/Notebook/Notes /Shared.md"
   printf 'group without a space\n' > "$trial/Notebook/Notes/Shared.md"
   ```

   Open `Notebook` and verify the two groups, breadcrumbs and note contents
   identify both `Shared.md` paths independently. Select `Notes ` with one
   trailing space as the Notebook. Verify only its `Shared.md` appears and
   reads `selected notebook`. Select `Notes` and verify `Sibling.md` appears
   and `Shared.md` reads `sibling notebook`. On Fedora, repeat with the portal
   available and in a disposable graphical session with the Zenity fallback.
7. Repeat navigation and view switching in both system color schemes at
   1040 × 680 and 550 × 370. Verify that long paths, source lines and code
   stay within their pane, both panes scroll as needed, and the selection,
   focus outline and pressed view can be identified by their shape and text.
   Compare fixture contents before and after the reader operations, accounting
   for deliberate fixture additions, deletion and rename.

## Read-only folder navigation

Run offline with a fresh disposable copy on Fedora WebKitGTK (portal and
Zenity fallback) and macOS WKWebView. Run the offline CLI and desktop build
gates in the [desktop setup instructions](../../desktop/README.md#prerequisites-for-a-verification-run)
before the native smoke test. Record the exact revision, fixture, OS, WebView,
picker, observed result and evidence location for each run.

```sh
trial=$(mktemp -d)
trial=$(cd "$trial" && pwd -P)
cp -R examples "$trial/Notebook"
notebook="$trial/Notebook"
mkdir "$notebook/A" "$notebook/AB" "$notebook/A " "$notebook/%20" "$notebook/Empty folder"
for folder in A AB 'A ' '%20'; do
  printf 'Fictional log in [%s]\n' "$folder" > "$notebook/$folder/Shared.md"
done
awk 'BEGIN { for (i = 1; i <= 300; i++) print "Fictional seed log entry", i }' >> "$notebook/Projects/Atlas/種.md"
cp -R "$notebook" "$trial/Before"
target/debug/rkn list "$notebook"
target/debug/rkn read "$notebook" 'Projects/Atlas/種.md'
```

1. Open `Notebook`. Verify **All notes** matches the CLI listing order,
   focus lands on the first note, and the reader waits for a selection.
   Use Tab or Shift+Tab and Enter to activate **Browse folders**, **Projects/**,
   **Atlas/** and `種.md`. Verify each folder transition focuses the new
   location, **Projects/** shows **Atlas/**, and **Atlas/** shows the seed log.
   Compare Source with CLI read output. Verify **Edit Source** is available
   and leave the file untouched.
2. Scroll down in Source. Use **Up**, **Show containing folder**, and **All
   notes**. Verify the source, scroll position and selection survive, and the
   current note is marked when visible. At the root, verify there is no **Up**
   action. Check that `A/`, `AB/`, `A /` and `%20/` each show only their own
   `Shared.md`, with exact spelling and distinct contents. `Empty folder/`
   should be absent because it has no listed notes.
3. With a folder displayed, cancel the picker and verify location, note and
   scroll survive. Confirm a new selection and verify it starts in **All
   notes**. Check keyboard focus and accessible names in both themes at
   1040 × 680 and 550 × 370, including wrapped locations, focus outlines and
   the full paths announced for folder and note buttons. Compare the fixture
   with its snapshot using `diff -r "$trial/Before" "$notebook"`.
4. Repeat the partial inspection and replaced-root cases from the smoke test
   while browsing folders. Verify the warning persists during browsing and
   an invalidated note read or failed replacement clears the previous paths.
   With an ordinary root draft active, verify folder actions are disabled.
   Switch to another note and back, then verify the original draft is still
   available. Discard it.
5. Browse to a folder and search for a phrase in a different folder. Open
   the second match with **Show source** and check the highlighted source
   line. Switch between **Read** and **Source**, then use **Show containing
   folder** and **Up**. Verify the note, highlight and reading scroll stay
   in place. Use **Back to results** and verify the submitted query, rows,
   selected result, focus and results scroll return while the sidebar stays
   in the parent folder.

## Keyboard focus and Notebook sidebar

Repeat these checks on macOS WKWebView and Fedora WebKitGTK in light and
dark modes and with forced colors where the WebView supports them.

1. Click the welcome and toolbar Open Notebook buttons, note and view
   buttons, the search input and the source editor. Verify that neither the
   native nor the custom focus outline appears. Place the caret, select text
   and type in both fields. Verify both outlines stay hidden while typing.
   Move the pointer away after each click and verify hover clears while
   selected and pressed states remain recognizable. Use Tab and Shift+Tab
   to traverse the same controls and verify the custom outline follows focus
   and disappears on the next pointer press.
   Use Tab to reach a search result, then use Enter to open it. Verify the
   source line shows the keyboard outline and the match stays highlighted.
   Use Tab or Shift+Tab to reach **Back to results**, and verify Enter
   restores the outline to the result.
2. At 1040 × 680 on a fresh window, verify the sidebar starts at 27% of the
   Notebook width. Drag from either side of its boundary and move beyond
   both limits. Verify the sidebar stops at 11rem and leaves at least 20rem
   for reading. Release away from the boundary and move the pointer again
   to confirm the width stops changing. Drag across note text in Read and
   Source and verify the drag does not select it. Release and select text
   normally. Where the device can cancel a pointer gesture, interrupt a drag
   and verify resizing stops and text selection works again. Repeat after
   narrowing past the stacked breakpoint during a drag.
3. Tab from the note list to the divider. Use Left and Right to resize,
   Home to reach the minimum, and End to reach the maximum. In the
   accessibility inspector, check for a vertical separator named
   **Notebook sidebar width** that controls the Notes navigation and reports
   its current and limiting widths. Narrow the window while the sidebar
   is at maximum and verify the width clamps. At or below 36rem, verify the
   stacked layout, absent drag target and skipped tab stop. Widen the window
   and confirm the divider returns. Open a fresh window to check the default.

## Explicit source save

Repeat on macOS and Fedora after building and launching the desktop binary
using the [desktop setup instructions](../../desktop/README.md#prerequisites-for-a-verification-run).
From the repository root, prepare this disposable Notebook. In the desktop
picker, select the printed `Notebook` directory.

```sh
trial=$(mktemp -d)
trial=$(cd "$trial" && pwd -P)
notebook="$trial/Notebook"
mkdir -p "$notebook/Nested/Deep" "$notebook/Other"
mkdir -p "$notebook/A"
sibling='A '
if ! mkdir "$notebook/$sibling"; then
  sibling=B
  mkdir "$notebook/$sibling"
fi
printf '\357\273\277# Same 🧭\r\n\tKeep  ' > "$trial/Shared original.md"
printf '\357\273\277# 観測 🧭\r\n\tKeep  ' > "$trial/Shared expected.md"
cp "$trial/Shared original.md" "$notebook/A/Shared.md"
cp "$trial/Shared original.md" "$notebook/$sibling/Shared.md"
cp examples/Inbox.md "$notebook/Conflict.md"
printf '\357\273\277# Lantern 🧭\r\n\tlast line  ' > "$notebook/Nested/Deep/Child.md"
printf '# Other Child\n' > "$notebook/Other/Child.md"
printf '[Lantern](Nested/Deep/Child.md#lantern)\n[Other](Other/Child.md)\n' > "$notebook/Links.md"
printf '[Outside](Notebook/Nested/Deep/Child.md)\n' > "$trial/Outside.md"
printf '\357\273\277first 🧭\r\n\tlast line  ' > "$notebook/Root.md"
printf '\357\273\277first 🧭\r\n\tlast entry  ' > "$trial/Expected.md"
printf '%s\n' "$notebook"
```

1. Open `Root.md`, select **Edit Source**, then **Save** untouched. Expect
   **Unchanged** and the same inode (compare the first column of
   `ls -i "$notebook/Root.md"` before and after). Edit `last line` to
   `last entry`, keeping the tab and trailing spaces. After Save, verify the
   BOM, uniform CRLF, emoji, and absence of a final newline.

   ```sh
   cmp "$trial/Expected.md" "$notebook/Root.md"
   target/debug/rkn read "$notebook" Root.md > "$trial/Read.md"
   cmp "$trial/Expected.md" "$trial/Read.md"
   ```

   Reopen the Notebook and check the canonical source again.
2. Open `A/Shared.md`, use the **…** button in the note heading, and
   choose **Split**. Type `shared` in the picker. Check that the current
   note is excluded, and choose the exact `$sibling/Shared.md` path before
   opening it as a tab. Try Escape or Cancel and verify focus returns to
   **…**. Reopen the picker, select the note, and check that focus moves
   into the new pane. Check the exact paths on the tabs and the consistent
   breadcrumbs and titles in both panes. In light and dark themes, check
   the border, secondary pane background, and keyboard focus indicators.
   Choose **Edit Source** in each pane. While the
   pane for `A/Shared.md` has focus, use an IME to change its heading to
   `# 観測 🧭`. Try the save shortcut during composition, then finish
   composition and save with Command+S on macOS or Ctrl+S on Fedora.
   Focus the other pane and edit its draft while the acknowledgement is
   pending if you can observe that interval. Confirm that the save and
   reread for A leave the other pane's draft, focus, selection and textarea
   scroll intact. Record separately if the save finished before you could
   switch focus. The Vue test forces this ordering with deferred IPC.
   Try window close and Notebook replacement with the other draft open.
   Close the split, reopen it through **… → Split**, and verify the other
   draft and selection return. Discard that
   draft and compare the canonical bytes.

   ```sh
   cmp "$trial/Shared expected.md" "$notebook/A/Shared.md"
   cmp "$trial/Shared original.md" "$notebook/$sibling/Shared.md"
   target/debug/rkn read "$notebook" A/Shared.md > "$trial/Shared read.md"
   cmp "$trial/Shared expected.md" "$trial/Shared read.md"
   ```

   Add an invalid UTF-8 `.md` file and reopen. Confirm that valid notes still
   open and the partial listing offers neither editing nor backlinks. Remove
   the invalid file. Add two root notes and reopen. Both should show the
   line-ending explanation and omit **Edit Source**.

   ```sh
   printf 'first\r\nsecond\n' > "$notebook/Mixed.md"
   printf 'first\rsecond' > "$notebook/Standalone CR.md"
   ```
3. Open the copied `Conflict.md` in **Edit Source** and change its draft.
   While the draft is open, replace the contents of that disposable file in
   place from the terminal.

   ```sh
   printf '# External fixture change\n' > "$trial/External.md"
   cat "$trial/External.md" > "$notebook/Conflict.md"
   ```

   Choose **Save**, then **Reread original note**. Confirm that the draft and
   on-disk source are both available, Save stays disabled, and
   `cmp "$trial/External.md" "$notebook/Conflict.md"` succeeds. Discard the
   draft before continuing.
4. With a draft open, move the selected root aside and put a replacement folder
   with identical original filenames and bytes at the old path. Save and
   confirm that the draft remains available to copy. Check the files and
   directory entries in both roots for changes. Discard the draft, then
   restore the original Notebook directory before continuing.
5. While editing, use the keyboard to try changing notes and opening another
   Notebook. Try closing a dirty window. On macOS, also try the application
   menu’s **Quit**, ⌘Q, and Dock **Quit**. Confirm that each leaves the draft in
   place. Use an IME and check that Save is disabled during composition.
   Confirm that **Discard changes** exits the draft. Verify that a clean
   window can close and that macOS **Quit** exits with a clean window.

6. With a nested draft active, move `Nested` into the disposable trial
   directory and put an identical copy at its old location. Save and
   confirm the draft stays available and both copies match the pre-save
   bytes. Repeat after a fresh reopen with a symlink at the old location.
   Reread must fail for the symlink case. Check that neither directory has
   leftover `.rk-*.tmp` files. Discard the draft and restore the original
   directory after each case. Move the line-ending fixtures outside the
   Notebook before the backlink check.
7. On the clean Notebook, open `Nested/Deep/Child.md` and choose **Find
   backlinks**. Verify only `Links.md` line 1 appears. The other
   `Child.md` should instead show line 2. Click a row and check the source
   opens as a fresh read. Switch tabs or Notebooks immediately after
   requesting backlinks and look for a late reply on the wrong note.
   Reopen the original Notebook, then move a listed source aside without
   reopening and refresh backlinks. An incomplete scan must show the
   inspection error without publishing rows.
8. Resize the window to check that live preview and the second pane stack
   cleanly. In split view, verify there is one **Search this Notebook** above
   both panes and that the pane headings align when side by side. Use Tab
   and Shift+Tab to reach both editors and the split
   controls, and check focus visibility and the exact path announced by the
   screen reader. With a saved note, close a background tab, then the
   active tab. Verify the next remaining tab opens. Close the split and
   reopen the Notebook to verify the tabs and backlink results clear.

## Markdown commands and draft history

Start with a fresh disposable Notebook from [Explicit source save](#explicit-source-save).
Use the embedded desktop build. Record the revision, OS, WebView and cases
observed. Use Command on macOS and Ctrl on Fedora. Before opening the
Notebook, copy the [normal-paragraph bold fixture](../../desktop/tests/fixtures/Markdown%20bold.md)
into it. Use this fixture to verify rendered bold. The tab-indented line in
`Root.md` forces literal Markdown in Read and live preview.

```sh
cp "desktop/tests/fixtures/Markdown bold.md" "$notebook/Markdown bold.md"
```

1. Edit `Root.md` and select `first 🧭` backwards. Open **Commands** with
   Shift+P plus the platform modifier. Check that focus lands on **Heading
   1** without an orange ring, including after reopening from a keyboard
   session. Tab and Shift+Tab through the choices to check visible focus.
   Press Escape and check that the editor returns with the selection
   intact. Open the palette again and apply **Bold**. The selected text should remain
   inside the markers. Use the controls and the modifier with Z and Shift+Z
   to undo and redo. Check native Edit-menu or context-menu history where
   available. Try the remaining commands using their displayed shortcuts
   with a caret and a selection. Check a multiline list ending at the next
   line's start and a fenced block wrapping existing backticks. At 550 × 370,
   open the palette using the keyboard. Check that Tab reaches each choice,
   the focused command remains visible, and Escape returns focus to the
   textarea with its selection and scroll intact. On macOS, check that Ctrl+B
   and Ctrl+K retain their native textarea behavior.
2. Undo back to the starting draft and apply only Bold to `first 🧭`.
   The live preview should still say **Showing literal Markdown for this
   note** because the next line is tab-indented and falls outside the
   supported paragraph structure.
   Before pressing **Save**, compare the disk file to the original below.
   Then save and compare the exact bytes on disk and through a CLI read.

   ```sh
   printf '\357\273\277first 🧭\r\n\tlast line  ' > "$trial/Authoring original.md"
   cmp "$trial/Authoring original.md" "$notebook/Root.md" # before Save

   printf '\357\273\277**first 🧭**\r\n\tlast line  ' > "$trial/Authoring expected.md"
   cmp "$trial/Authoring expected.md" "$notebook/Root.md" # after Save
   target/debug/rkn read "$notebook" Root.md > "$trial/Authoring read.md"
   cmp "$trial/Authoring expected.md" "$trial/Authoring read.md"
   ```
3. Open `Markdown bold.md`. Check bold text in Read and live preview, and
   compare it with the literal markers in Source. Toggle **Bold** with
   only the interior selected, then undo and repeat with the full
   `**bold text**` selected. In both cases only that pair of markers
   should disappear, and Undo should restore the exact text, selection
   direction, and scroll. Check that the neighboring strong span remains.
   Select one word and open **Commands**. Return to the textarea with the
   palette still open and select a different word without editing. Tab back
   to **Bold** and activate it. Check that only the new selection changes.
   Try escaped, nested, or unclosed markers and Markdown containing
   links, embeds or inline HTML in a disposable draft. The unsupported
   text should stay literal, with no activated link or loaded media.
4. Edit both identical `Shared.md` fixtures using **…** and **Split**. Type a
   short run in the first pane and apply Bold. Edit the second pane last,
   then focus the first textarea. Press the platform Undo shortcut once
   and check that only Bold is removed. Press it again to remove the typing
   run. Redo twice and check that typing returns before Bold. Confirm the
   second pane stays unchanged throughout. Focus it and confirm Undo removes
   its edit and Redo restores it while the first pane stays unchanged.
   Repeat with consecutive Backspace presses and check that moving the caret
   starts a new undo step. Try native history from the Edit menu or context
   menu with focus in the first pane after editing the second. The second
   pane must retain its text and undo step. Switch tabs, close the split,
   reopen it, and check selection and scroll after Undo and Redo.
5. Commit Japanese IME text and check that one Undo removes the whole
   composition, including the final text. Start another composition and
   cancel it. Check that cancellation adds no undo step. Try formatting,
   keyboard and native history, and Save during composition. Check that
   the draft and textarea agree and that history resumes after composition.
   Discard both drafts and compare each file with `"$trial/Shared original.md"`.
6. Apply a command to `Conflict.md` and repeat the external change and reread
   procedure above. Undo and redo inside the draft and confirm Save remains
   disabled and the external comparison is still shown. Discard and start
   editing again. Undo should be unavailable in the new draft.
7. On Fedora, select a word in the textarea and click **Commands**. Check
   that the selection stays visibly highlighted and no orange button ring
   appears. Click **Bold** and check that the word stays selected inside the
   markers and **Commands** stays open. Select a different word, click
   **Bold** again, and check that only the new word changes. Click
   **Commands** again and check that it closes with the current selection
   still highlighted. Reopen with Ctrl+Shift+P and press it again while
   **Heading 1** has focus. Check that the palette closes and focus and
   selection return to the textarea. Repeat with Escape.

## Search note text, filenames and folders

Run on Fedora and macOS with the embedded desktop build and CLI from the same
revision. Start with a fresh disposable copy of `examples` as above. Add the
long-note fixture from step 3 before opening it. Record the revision, OS and
WebView, and keep an untouched copy for a recursive diff.

```sh
target/debug/rkn --version  # rkn 0.0.3
target/debug/rkn search "$trial/Notebook" Friday
target/debug/rkn search "$trial/Notebook" 'Lantern 300'
cp -R "$trial/Notebook" "$trial/Search baseline"
```

1. Tab to **Search this Notebook** and press Enter with `friday` entered.
   Compare the two paths, one-based lines and excerpts with the CLI's
   `Friday` results. Check that the initial excerpts mark matching text
   in its original case. Desktop search and emphasis use locale-independent
   lowercase comparison per Unicode scalar. They use no normalization,
   locale-specific rules or full case folding (`ß` and `ss` are distinct).
   Ordinary CLI search remains case-sensitive, and indexed CLI search
   still uses SQLite `unicode61`. Change the textbox to `unsent` without
   submitting, then follow **Show source**.
   Source must focus and center the exact line and mark the first 256
   literal occurrences of `Friday` on it. Toggle **Read** and **Source**
   to verify the same phrase stays marked in visible preview text and on
   the verified source line. **Back to results** restores the submitted query,
   the rows, scroll position and focus on the activated result. Repeat with
   the other result and with `Lantern 300` near the end of the long note.
   Try an absent phrase and an empty query and check the respective
   no-match and phrase-validation messages.
2. Search `friday` again. Append a line to one matching file from the terminal,
   outside the excerpt. Its old **Show source** must report changed source
   and leave the results visible. Use **Search again**, then open the updated
   result. Restore the intentionally edited file from the baseline. With a
   fresh search before each change, repeat with a case-only edit of the match,
   a file permission change, and an identical-byte replacement.
3. Start a search and open another Notebook while it runs. No old rows or
   source may appear in the replacement. Repeat with picker cancellation and
   verify the original session survives. Search the partial fixture with an
   invalid UTF-8 note and verify **Search incomplete** even with zero results.
   Add a matching Markdown path after opening a clean Notebook and verify that
   it stays out of results until reopened.
4. From a root-level result, start editing and check that Search and Back are
   disabled. Repeat during IME composition and during the external-change
   save and reread steps above. Verify that the draft and existing close
   guards still work. Use a separate copy for deliberate saves.
5. Run `diff -r "$trial/Search baseline" "$trial/Notebook"` after undoing
   deliberate fixture changes. Search and navigation should leave no diff.
6. On the disposable copy, add an exact-text fixture and reopen the Notebook.

   ```sh
   printf '\357\273\277Intro\r\nStandalone\r <b>種🧭.[X]</b>  <b>種🧭.[X]</b> <b>種🧭.[x]</b>' \
     > "$trial/Notebook/Search literal.md"
   ```

   Search for ` <b>種🧭.[X]</b> ` including the surrounding spaces. Verify both
   space-delimited occurrences are marked with their original case. The final
   lowercase variant lacks the required trailing space. Search again for
   `<b>種🧭.[x]</b>` without surrounding spaces and verify all three are marked.
   The tag-like text should display literally. Inspect Source text content
   against the fixture for the BOM, CRLF, standalone CR and missing final
   newline. Open that note from the sidebar and verify Source and Read have
   no remaining highlights.

### Path matches

Before opening a disposable Notebook, create these fixtures alongside its
existing notes.

```sh
mkdir -p "$trial/Notebook/Search.[X]/Deep" "$trial/Notebook/Empty.[X]"
printf 'Fictional entry\n' > "$trial/Notebook/Search.[X]/Deep/Note.md"
printf 'Fictional entry\n' > "$trial/Notebook/Search.[X]/Deep/Search.[X].md"
printf 'Search.[X] in the body\n' > "$trial/Notebook/Search.[X]/Body.md"
```

1. Search for `search.[x]` from a different folder. Expect a line result for
   `Body.md`, a **Folder match** for `Deep/Note.md`, and a single **Filename
   match** for `Deep/Search.[X].md`. Check the full relative paths and
   subtle marks in matching filename and folder components without
   changing the spelling, spacing or separators. Searching
   `Empty.[X]` returns no rows for the empty folder.
2. Use **Open note** on each path row. Verify it opens the exact note in Read
   view without a line marker or highlight, and **Back to results** restores
   focus to the row. Use **Show source** on the body row to confirm the
   normal line jump and highlight.
3. Search again, then change a path result's contents in the disposable copy.
   Its old **Open note** should report the changed source. Refresh the search
   and reopen the result. Start a draft and verify Search and Back to results
   are disabled until the draft is resolved.

## Create a note in the selected folder

Use a disposable copy of the fictional Notebook. Also try an empty folder
opened as a Notebook.

1. Open **New Note** from All notes or Notebook root. Tab through the dialog
   and confirm the Notebook's full path, the labeled name field and the two
   actions. Type a name, then press Escape. Focus returns to **New Note** and
   the folder has no new file.
2. Browse to `Projects/Atlas/`. Open **New Note** and check the absolute
   destination. Try `../Escape` and `Decisions.md`. Check the error and
   confirm the existing note's bytes are unchanged. Unicode names such as
   `種` and `Field notes 1.2` are allowed, with up to 252 UTF-8 bytes before
   the optional lowercase `.md`. Leading or trailing whitespace, a trailing
   period in the stem, control characters, `< > : " / \ | ? *`, repeated
   `.md` extensions and Windows device names such as `CON.notes` are rejected.
   Equivalent spellings collide. Close the form and open **New Note** after
   the collision.
3. Create `Field notes`. Check that exactly one zero-byte `Field notes.md`
   appears, the sidebar selects it and focus moves into its source editor.
   With another name, double-click **Create** and verify one new file. On
   macOS, Control-click the **New Note** button before opening the form
   normally and verify that at most one form opens.
   Type and save some text, then find the note by filename and body search
   without reopening the Notebook.
4. Keep an edited draft in a tab and a second note in Split. Create another
   note and return to the draft. Check the text, selection and split. With a
   separate disposable copy, rename the destination folder after opening the
   form and before Create. Check the error and confirm neither folder
   contains the proposed note.
