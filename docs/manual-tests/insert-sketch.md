# Insert Sketch desktop walkthrough

Use a disposable copy of a fictional Notebook with two editable notes and a
desktop build containing both sketch IPC commands. Record the OS, WebView and
input hardware used.

1. Open one note in **Edit Source**. Place the caret in its Markdown and choose
   **Insert Sketch**. In **Pen only**, draw a light-to-heavy line and a dot
   with a supported pen. On Linux, check that the native GTK route produces
   varying width. On other platforms, check for varying width when the
   WebView provides pressure. Try touch, mouse and trackpad input and confirm
   that they make no marks. A primary press delivered to the canvas as mouse
   input should show a hint about **Mouse or trackpad**. Explicitly select
   **Mouse or trackpad (fixed width)** and confirm that mouse, trackpad, or mouse-classified
   stylus input draws at a fixed width.
2. Use the pen eraser where supported or **Erase stroke** to erase groups of
   ink. Confirm that one **Undo stroke** removes the entire light-to-heavy
   contact and one **Redo stroke** restores it. Repeat undo and redo for an
   eraser contact. Interrupt a contact by losing focus. Check that visible ink
   remains a single undo step and that a
   fresh contact starts without connecting across the gap.
3. Choose **Cancel sketch**. Check the source, selection and note folder for
   changes. Repeat and choose **Publish sketch**. Confirm there is one new
   sibling SVG that opens in an ordinary SVG viewer and one relative Markdown
   image reference in the draft. Check source Undo and Redo, including the
   caret. Verify the note on disk still has its original bytes until **Save**.
4. Save the note first. Select the whole image reference or put the caret
   inside it and choose
   **Insert Sketch**. Edit and publish. Check that only that reference changes,
   the default Sketch label stays intact, and both immutable SVGs still open independently.
   In a disposable copy, change the SVG's whitespace and confirm that reopening
   refuses it. A reference containing a URL, title, custom label, or directory does not reopen.
5. Edit both split panes. Publish from either pane and confirm the other pane's
   source stays intact. When an IPC reply can be delayed, move focus or change
   the source selection while publishing, then repeat with the original split
   closed. Check that the app shows a selectable reference for the original
   note and leaves both sources and current focus alone.
6. On Linux, repeat with the canvas partially clipped by scrolling. Try
   starting outside the visible drawing area and moving an active contact
   past the clip, then back inside before lifting. Verify that outside ink is
   rejected and a fresh contact is needed after crossing the boundary.
   During another contact, scroll the canvas or move focus to the other
   split pane or another window. Verify that late samples do not resume the
   old stroke or mark the other pane. Return focus and start a fresh stroke.

## Fedora pen input

On Fedora with WebKitGTK 2.54.3, the Lenovo pen drew in **Mouse or trackpad**
alongside the mouse and trackpad in the earlier WebView-only desktop build.
The first publish attempt failed silently. A retry passed publish, save and
reopen in **Mouse or trackpad** mode.

The physical GTK probe captured 766 pressure samples ranging from 0.002 to
0.892. The exact integrated desktop build still needs an on-device **Pen
only** test, including the pressure, eraser, focus, split and scroll checks
above.

### Screenless Wacom (not yet verified)

In [GNOME's Wacom Tablet settings](https://help.gnome.org/gnome-help/wacom-multi-monitor.html),
map the tablet to the single monitor showing RuneKnowledge. Try a
light-to-heavy line in Xournal++ as a control, then repeat in **Pen only**
inside Insert Sketch. Check for varying width, not just a visible mark.
Try the hardware eraser if present, then **Erase stroke**. If a press reaches
the canvas as mouse input, try **Mouse or trackpad** for fixed-width input.
Record the tablet model and the results for each mode.
