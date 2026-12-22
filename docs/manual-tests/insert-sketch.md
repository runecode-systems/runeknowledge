# Desktop Ink walkthrough

Use a disposable copy of a fictional Notebook with two editable notes and a
desktop build containing both sketch IPC commands. Record the OS, WebView and
input hardware used.

1. Open one note in **Edit Source**. Place the caret in its Markdown and choose
   **Add Ink**. Check that the floating window starts beside the visible
   caret, including at the end of a scrolled line, without shifting the note.
   In **Pen only**, draw a light-to-heavy line and a dot
   with a supported pen. On Linux, check that the native GTK route produces
   varying width. On other platforms, check for varying width when the
   WebView provides pressure. Try touch, mouse and trackpad input and confirm
   that they make no marks. A primary press delivered to the canvas as mouse
   input should show a hint about **Mouse or trackpad**. Explicitly select
   **Mouse or trackpad** and confirm that mouse, trackpad, or mouse-classified
   stylus input draws at a fixed width.
2. Use the pen eraser where supported or **Erase** to erase groups of
   ink. Confirm that one **Undo stroke** removes the entire light-to-heavy
   contact and one **Redo stroke** restores it. Repeat undo and redo for an
   eraser contact. Interrupt a contact by losing focus. Check that visible ink
   remains a single undo step and that a
   fresh contact starts without connecting across the gap.
3. Choose **Cancel ink**. Check the source, selection and note folder for
   changes. Repeat, enter a custom title (for example, `Network layout`),
   and choose **Add to note**. Confirm there is one new
   sibling SVG that opens in an ordinary SVG viewer and one relative Markdown
   image reference in the draft. Check source Undo and Redo, including the
   caret. Verify the note on disk still has its original bytes until **Save**.
4. Open the titled Ink control in the authored view before Save. Confirm
   it opens the existing strokes. Close it and check focus returns to the
   same control. Turn on **Show all ink** in the editor/live preview and
   later in Read; check every embedded piece appears inline in order.
   Use **Raw Markdown** or **Source** to inspect the exact relative image link.
   Save the note, confirm the title also opens the read-only canvas there,
   and check an existing `![Sketch](rkn-sketch-….svg)` displays as **Ink**.
   In Raw Markdown, select the whole image reference or put the caret
   inside it and choose
   **Add Ink**. Edit and publish. Check that only that reference changes,
   the chosen title stays intact, and both immutable SVGs still open independently.
   In a disposable copy, change the SVG's whitespace and confirm that reopening
   refuses it. An image destination containing a URL or directory, or a literal code example, is not an Ink control.
5. Edit both split panes. Publish from either pane and confirm the other pane's
   source stays intact. When an IPC reply can be delayed, move focus or change
   the source selection while publishing, then repeat with the original split
   closed. Check that the app shows a selectable reference for the original
   note and leaves both sources and current focus alone.
6. On Linux, repeat with the canvas partially clipped by scrolling. Try
   starting outside the visible drawing area and moving an active contact
   past the clip, then back inside before lifting. Verify that drawing resumes
   without an off-paper mark or a line joining the two visible segments.
   Undo once and verify that both segments are removed. A contact started
   outside the visible paper must not start drawing on entry.
   During another contact, scroll the canvas or move focus to the other
   split pane or another window. Verify that late samples do not resume the
   old stroke or mark the other pane. Return focus and start a fresh stroke.

## Canvas and controls

1. In a regular-width editor, write a short three-line paragraph and draw
   two boxes joined by an arrow. Move the floating window by its title bar,
   resize from each corner, and use **Expand** and **Restore**. Verify that
   the note does not reflow, the prior window position and size are restored,
   new pen strokes still track the tip, and Undo/Redo still include the old
   strokes. Tab to the title grip or bottom-right corner and try the arrow
   keys for keyboard move/resize. Verify the rail stays outside the paper.
2. With focus in the sketch editor, hold the pen over the paper and press
   **E** to switch to Erase. Erase one part of the diagram, then press **D**
   to recall the last pen and redraw without moving keyboard focus. Tab to a pen and Erase and
   activate each with Space or Enter. Check that the keyboard focus outline
   and pressed tool are independently visible. Tab through the input selector,
   history, Add to note and Close. Check that the tool shortcuts
   leave the input selector, title field, and Markdown source alone.
3. Repeat in light and dark appearance, in both sides of a split, and with
   the window narrow enough to stack the panes. At normal size, verify that
   the paper takes most of the floating window and the tool buttons and Undo are within one tap.
   At narrow sizes, check that controls wrap
   without clipping, the entire paper width fits, and all actions can be
   reached by tabbing or scrolling. Trigger the mouse-input hint in Pen only
   and check that showing and clearing it leaves the paper in place.
4. Before adding ink, confirm the Markdown source is unchanged. Choose
   **Add to note** and verify the image reference appears in the draft. Use **Save**
   and verify the reference is present in the disposable note on disk.

## Fedora pen input

On Fedora with WebKitGTK 2.54.3, the Lenovo pen drew in **Mouse or trackpad**
alongside the mouse and trackpad in the earlier WebView-only desktop build.
The first publish attempt failed silently. A retry passed publish, save and
reopen in **Mouse or trackpad** mode.

The physical GTK probe captured 766 pressure samples ranging from 0.002 to
0.892. On the integrated pen and close-fix build, the owner reported passing
first stroke, pressure, eraser, finger rejection, re-entry and clean close on
his Fedora ThinkPad. Repeat the canvas and controls walkthrough on the
polished build and record the split, focus and scroll results for that build.

### Everyday Ink on the Fedora ThinkPad

Record the RuneKnowledge revision, Fedora session type, WebKitGTK version,
and pen model. Use a fresh disposable copy of a fictional Notebook.

1. In **Pen only**, make a light-to-heavy **Fountain** stroke at the default
   width. Verify that pressure varies the width from the first contact.
   Repeat with **Ballpoint** and verify an even line. In **Mouse or trackpad**,
   verify that Fountain draws at its set width. Return to **Pen only** and
   check that touch and mouse still leave the paper alone.
2. Select a blue pin and a distinct width on Fountain. Write a word, switch
   to **Highlighter**, and sweep over the word. Check that the highlight
   stays behind the blue, with even coverage where the pass crosses itself.
   Make another pass over part of the first. Only the overlap between
   contacts should deepen. Tap **Fountain** once and verify the exact blue
   and width. Repeat with Ballpoint, and check that **D** recalls that pen
   after **E**.
3. With Highlighter held down, move off the visible canvas, re-enter at
   another position, and lift. Check for two runs with no bridge. Undo
   once, then redo once. Repeat with Fountain, then erase a stroke and
   undo the erasure. Expand and restore and check the same drawing and
   history are present.
4. In **Pen only**, use the physical pen to open **Color** and tap the
   controls over the paper. Enter a six-digit hex value and move an RGB
   slider. The full hex value and stroke sample should update in the same
   picker, without a second color window. Check Fountain's tapered sample
   in **Pen only** and even sample in **Mouse or trackpad**, and check the
   Highlighter sample over its reference line. Open **Edit pins** to replace
   a pin and move it one slot. Resize with **Color** open, then Tab to a
   pinned swatch and press Escape. The picker should close, focus should
   return to **Color**, and the sketch and undo history should remain intact.
   Back in **Pen only**, verify the next pen contact draws with the selected
   color at the tip. Check pin order with the keyboard. Hover, then interrupt
   a different color before lifting.
   Neither should add a recent. Use that color on a completed mark; it
   should appear once in Recent and the pin order should stay the same.
   Close and reopen the floating window, then restart the app and check
   pin order and per-tool styles again.
5. Add the drawing to the note and save. Open the resulting sibling SVG
   directly in Firefox or another standalone SVG viewer. Check blue,
   width, transparency, foreground ordering, and the re-entry gap. Include
   a wide stroke at a paper edge. View the same SVG in both wide and tall
   SVG viewports and check that ink stops at the 960×600 paper boundary.
   Reopen the Ink in RuneKnowledge and check against the external rendering.
6. In the disposable copy, open an existing stylus-v1 SVG through an Ink
   reference. The [legacy test SVG](../../desktop/tests/fixtures/everyday-ink/legacy.svg)
   can be copied beside a disposable note as
   `rkn-sketch-0123456789abcdef0123456789abcdef.svg` and linked with a
   relative Markdown image reference. Record its checksum before opening and after editing and
   publishing a new colored mark. The old asset should have the same
   checksum and appearance in the external viewer. Check the new sibling
   contains the old strokes and the new mark and reopens in both viewers.

### Screenless Wacom (not yet verified)

In [GNOME's Wacom Tablet settings](https://help.gnome.org/gnome-help/wacom-multi-monitor.html),
map the tablet to the single monitor showing RuneKnowledge. Try a
light-to-heavy line in Xournal++ as a control, then repeat in **Pen only**
inside Add Ink. Check for varying width, not just a visible mark.
Try the hardware eraser if present, then **Erase**. If a press reaches
the canvas as mouse input, try **Mouse or trackpad** for fixed-width input.
Record the tablet model and the results for each mode.

## Fedora: Insert wheel and text placement

Use the exact PR number and commit given with the review. Close the prior
desktop test window before launching a new one. Start from an already
configured Fedora test machine (including the earlier Rust 1.97.1, Node,
and system WebKitGTK prerequisites). This uses a fresh worktree, a fictional
Notebook and isolated app data; stop on a missing offline dependency rather
than substituting a different toolchain.

```bash
(
  set -e
  PR=<pr-number>
  SHA=<full-reviewed-commit>
  repo="$HOME/code/runecode-systems/runeknowledge"
  [ ! -f "$HOME/.cargo/env" ] || . "$HOME/.cargo/env"
  git -C "$repo" fetch origin "refs/pull/$PR/head"
  test "$(git -C "$repo" rev-parse FETCH_HEAD)" = "$SHA"
  mkdir -p "$HOME/code/worktrees/runeknowledge"
  worktree=$(mktemp -d "$HOME/code/worktrees/runeknowledge/pr$PR-ink.XXXXXX")
  git -C "$repo" worktree add --detach "$worktree" "$SHA"

  unset PKG_CONFIG_PATH PKG_CONFIG_LIBDIR PKG_CONFIG_SYSROOT_DIR
  export PKG_CONFIG=/usr/bin/pkg-config
  trial=$(mktemp -d -t rkn-ink-placement.XXXXXX)
  mkdir -p "$trial/Notebook"
  cat > "$trial/Notebook/Ink placement.md" <<'NOTE'
# Ink placement

First paragraph ends here.

echo echo café 東京 words in a row with **bold** and an [existing link](https://example.com).

A second paragraph.

The literal ``tiny code`` is not an attachment target.

> ~~~md
> This example is not an attachment target.
> ~~~

The literal ``first
middle
last`` spans several lines.

> - ~~~md
>   This quoted list example is not an attachment target.
>   ~~~

The [nested URL](https://example.org/a(b)/inside) should stay intact.
NOTE
  printf '# Split note\n\nUnchanged sibling.\n' > "$trial/Notebook/Split note.md"
  printf '\nOpen this test Notebook: %s/Notebook\n\n' "$trial"

  cd "$worktree/desktop"
  npm ci --offline --no-audit --no-fund
  npm run build
  cargo +1.97.1 build --manifest-path src-tauri/Cargo.toml --locked --offline --features tauri/custom-protocol
  XDG_DATA_HOME="$trial/app-data" XDG_CONFIG_HOME="$trial/app-config" XDG_CACHE_HOME="$trial/app-cache" \
    ./src-tauri/target/debug/runeknowledge-desktop
)
```

1. Choose **Insert → Ink**. Move over the second `echo` and check only
   that word is highlighted. Click, give the ink a distinct title, draw,
   then choose **Add to note**. The first `echo` and surrounding text should
   remain unchanged. **Raw Markdown** shows the second word inside an
   ordinary relative SVG link and the first word untouched.
2. Repeat by dragging from `café` into `東京` and then lifting. Confirm
   the selected words stay visible and appear once; open the titled control.
   Deliberately drag across `**bold**`, into an existing Markdown link,
   or across a hard line break. The surface should explain why that range
   isn't available and make no edit. Ranges within a single raw Markdown
   line may span visually wrapped rows. Narrow a split pane and repeat;
   hovering or dragging must not make the source jump. Neither words in
   multiline backtick code nor in the quoted list fence should accept
   ink. The word inside the nested URL is not a placement target. Toggle
   Raw Markdown and verify that direct **Add Ink** also refuses a caret
   inside these spans without changing the source.
3. Place point ink to the right of **First paragraph ends here.**, then
   on the empty line between paragraphs. The insertion marks should follow
   the actual point rather than attaching to a nearby word. Confirm the text
   is still there and the pane doesn't jump when the floating window opens.
4. In Raw Markdown, put the caret at a legal position, then use
   **Ctrl+Shift+L** (macOS **⌘⇧L**), activate **Ink** with Enter, and use
   arrows/Home/End and Enter to place it. Shift+arrow selects a range.
   Repeat with Escape from both the wheel and placement; neither writes
   anything, and focus returns to the initiating editor or button.
5. While placement is open in the split, close the split or reload the
   Notebook. Late placement must not land in the other pane. Save, reopen
   the edited note, verify both titled attachments still open at the right
   words, and test **Show all ink** and Raw Markdown. Check that the original
   SVGs open independently and that the untouched split note stays unchanged.
6. In **Pen only**, move the floating window, resize from each corner,
   expand, restore, and try a light-to-heavy line in every geometry. The
   pen should track the tip and preserve existing undoable ink. This is
   the physical Fedora/GTK check, not covered by renderer tests.

7. During an unpublished drawing, press **Ctrl+S** (macOS **⌘S**) and
   confirm the ink window and strokes stay open while the note's Save is
   disabled. Choose **Add to note**, then Save normally. Close a reopened
   Ink window and check that **Commands** cannot format the hidden source
   until you switch to **Raw Markdown**.

## Fedora GTK pen buttons on a ThinkPad

Record the ThinkPad model, pen model, Fedora version, GTK/WebKit version,
desktop session (Wayland or X11), and any OS pen button mapping. Start with a
disposable Notebook and a fresh detection session.

1. On the ThinkPad X1 2-in-1 Gen 10 with the Lenovo pen, start in **Pen
   only**. Draw a pressure-varying stroke and check that the tip-side switch
   still erases without selecting the Eraser tool. In **Settings → Ink**,
   choose **Detect buttons**. Use the farther switch for Button 1. Press and
   release once in hover, then once with the tip held against the test area.
   Record the pen name and GTK button number in both contexts. The reported
   switch on this setup is GTK button 3. Check that mouse, touch, and bare
   tip presses do not advance the prompt. An actual eraser contact may be
   shown as **Native eraser** and should leave the prompt unchanged.
2. Confirm the first completed pair of checks leaves detection open until
   you choose **Save one button**. Verify that Settings shows one set of
   **Tap** and **Hold** controls. Its defaults are **Toggle Pen / Highlighter**
   and **Open tool and color palette**. Run steps 6–8 with this switch in
   place of Button 2 and repeat the native erase and pressure check from
   step 1.
3. With a pen that delivers two distinct GTK switches, repeat detection.
   Choose **Check another switch**, test the second switch in hover and
   contact, then choose **Save two buttons**. A duplicate GTK button, a
   mismatched hover and contact pair, a second pen, or a switch that
   produces only mouse input or system shortcuts must not qualify as a
   second switch. Verify that stopping an incomplete attempt leaves
   bindings inactive. If only one switch qualifies, restart detection and
   choose **Save one button** after checking it. Rapid GTK double-click
   companions should count as one press/release pair.
4. Change a binding to **None**, verify it has no effect, then restart the
   app. Check that bindings are inactive until fresh detection and custom
   actions return for the matching pen name and GTK button. Reverse the
   detection order on a two-switch pen and verify custom actions follow
   their GTK buttons. Use **Restore default bindings** and **Clear pen and
   bindings**. Escape or **Close Settings** should return focus to **Settings**.
5. For a two-switch pen, open **Add Ink** in **Pen only** and draw a
   pressure-varying stroke. A quick Button 1 release should Undo once.
   Hold Button 1 for more than 350 ms and check that Erase is active. Release and confirm Draw
   returns without Undo. Press Button 1 again and bear down immediately on
   the tip. The first contact should erase the mark, even before the hold
   timer expires. Release the button during contact and move the tip. Verify
   the next sample uses the previously chosen tool. Repeat with Erase already
   selected and with the hardware eraser end. Compare tip pressure and
   eraser-end strokes before and after detection.
6. Repeat with a pending Tap and an active Hold. Leave the canvas, leave
   proximity, switch focus to the source pane and to another application,
   switch to **Mouse or trackpad**, or close the Ink panel. Release the switch
   after returning. Check for a late Tap, a stuck Erase, or a stale palette, and
   start a fresh pen stroke. In split view, check that a press applies only
   to the owning panel. Use Tab and Enter to activate **Undo stroke**, and
   check that **D** and **E** still select Draw and Erase while Ink has focus.
7. Choose Ballpoint or Fountain and set its color and width. Tap Button 2
   to select Highlighter and set a different color and width. Tap Button 2
   twice, checking each tool retains its own settings. Hold Button 2 near
   each edge of the paper. The existing tool and color controls should open
   near the tip within the visible paper. Release the side button and use
   the tip to select a control. Check that the release does not toggle
   tools and using the controls does not draw on the paper.
8. Close the near-tip controls with Escape or by clicking outside. Repeat
   while lifting out of pen proximity, switching focus, and moving the
   floating panel. Confirm the controls dismiss and a fresh tip stroke
   works. With Ink focused, press **P** to open the same controls, use Tab
   and Shift+Tab to navigate them, then press Escape to close them.
