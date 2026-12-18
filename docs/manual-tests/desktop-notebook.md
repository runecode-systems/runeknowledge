# Desktop Notebook smoke test

Build with the [desktop setup instructions](../../desktop/README.md#prerequisites-for-a-verification-run), then run the checks below.

Run the same checks offline on each platform using a disposable fictional copy.
From the repository root, prepare the fixtures and print the expected order.

```sh
trial=$(mktemp -d)
trial=$(cd "$trial" && pwd -P)
cp -R examples "$trial/Notebook"
mkdir "$trial/Empty"
target/debug/rkn list "$trial/Notebook"
target/debug/rkn read "$trial/Notebook" 'Projects/Atlas/Meeting notes.md'
```

1. Choose `Notebook`. Verify the four CLI paths appear in order, including
   `Projects/Atlas/種.md`. Use Tab and Enter to open a note. Compare the
   selectable source with CLI output and switch quickly between two notes.
2. Reopen the picker and cancel. Verify the current list and note remain visible.
   Reopen it and select `Empty`. Verify the empty message and that the old
   note disappears. Switch back and confirm the list belongs to the new session.
3. Add a bad UTF-8 note and a literal HTML-like note to the disposable copy.

   ```sh
   printf '\377' > "$trial/Notebook/Bad.md"
   printf '\357\273\277  <b>種</b>\r\n\tlast line' > "$trial/Notebook/Literal.md"
   ```

   Reselect the folder. Verify a one-entry warning, usable valid paths, and
   literal, selectable source with spacing intact. Delete the disposable
   `Literal.md` externally and click it again to check the read error.
4. With the folder still selected, rename it and put an empty directory at its
   old path. Clicking an old path should clear the session and ask for a new
   folder. Compare the fixture contents before and after the app operations,
   accounting for the intentional changes in steps 3 and 4.
5. Create sibling folders whose names differ by one trailing space.

   ```sh
   mkdir "$trial/Notes" "$trial/Notes "
   printf 'selected notebook\n' > "$trial/Notes /Shared.md"
   printf 'sibling notebook\n' > "$trial/Notes/Shared.md"
   printf 'outside the selection\n' > "$trial/Notes/Sibling.md"
   ```

   Select the folder named `Notes ` with one trailing space. Verify that only
   `Shared.md` appears and opens with the text `selected notebook`. Select
   `Notes` and verify that `Sibling.md` appears and `Shared.md` opens with the
   text `sibling notebook`. On Fedora, repeat with the portal available and in
   a disposable graphical session where the picker falls back to Zenity.
