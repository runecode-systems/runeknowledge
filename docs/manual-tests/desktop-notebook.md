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
   Compare Source with CLI read output and verify the nested note has no
   **Edit Source** action.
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
   With a root draft active, verify folder actions and note switches are
   disabled and the draft remains bound to its original note. Discard the draft.
5. Once desktop search and verified source navigation are integrated, search
   from a folder for a note in a sibling folder. Verify **Show source** and
   **Back** preserve the evidence, query, selection and scroll.

## Explicit source save

Repeat on macOS and Fedora after building and launching the desktop binary
using the [desktop setup instructions](../../desktop/README.md#prerequisites-for-a-verification-run).
From the repository root, prepare this disposable Notebook. In the desktop
picker, select the printed `Notebook` directory.

```sh
trial=$(mktemp -d)
trial=$(cd "$trial" && pwd -P)
notebook="$trial/Notebook"
mkdir -p "$notebook/Nested"
cp examples/Inbox.md "$notebook/Conflict.md"
cp 'examples/Projects/Atlas/種.md' "$notebook/Nested/Child.md"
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
2. Open the nested note. Confirm **Read** and **Source** work. Confirm **Edit
   Source** is absent. Add an invalid UTF-8 `.md` file, reopen, and confirm that
   the partial listing also offers no editing. Remove that fixture before
   continuing. Add two root notes and reopen the Notebook. Both should show the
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
   directory entries in both roots for changes.
5. While editing, use the keyboard to try changing notes and opening another
   Notebook. Try closing a dirty window. On macOS, also try the application
   menu’s **Quit**, ⌘Q, and Dock **Quit**. Confirm that each leaves the draft in
   place. Use an IME and check that Save is disabled during composition.
   Confirm that **Discard changes** exits the draft. Verify that a clean
   window can close and that macOS **Quit** exits with a clean window.
