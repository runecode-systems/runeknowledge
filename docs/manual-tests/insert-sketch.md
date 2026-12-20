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
2. Use the pen eraser where supported or **Erase** to erase groups of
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

## Canvas and controls

1. In a regular-width editor, write a short three-line paragraph and sketch
   two boxes joined by an arrow beside or below it. Check that there is room
   for both, with the paper edges visible and no controls covering the ink.
2. With focus in the sketch editor, hold the pen over the paper and press
   **E** to switch to Erase. Erase one part of the diagram, then press **D**
   and redraw it without moving keyboard focus. Tab to Draw and Erase and
   activate each with Space or Enter. Check that the keyboard focus outline
   and pressed tool are independently visible. Tab through the input selector,
   history, Publish sketch and Cancel sketch. Check that the tool shortcuts
   leave the input selector and the Markdown source alone.
3. Repeat in light and dark appearance, in both sides of a split, and with
   the window narrow enough to stack the panes. Check that controls wrap
   without clipping, the entire paper width fits, and all actions can be
   reached by tabbing or scrolling. Trigger the mouse-input hint in Pen only
   and check that showing and clearing it leaves the paper in place.
4. Before publishing, confirm the Markdown source is unchanged. Publish the
   sketch and verify the image reference appears in the draft. Use **Save**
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

### Screenless Wacom (not yet verified)

In [GNOME's Wacom Tablet settings](https://help.gnome.org/gnome-help/wacom-multi-monitor.html),
map the tablet to the single monitor showing RuneKnowledge. Try a
light-to-heavy line in Xournal++ as a control, then repeat in **Pen only**
inside Insert Sketch. Check for varying width, not just a visible mark.
Try the hardware eraser if present, then **Erase**. If a press reaches
the canvas as mouse input, try **Mouse or trackpad** for fixed-width input.
Record the tablet model and the results for each mode.
