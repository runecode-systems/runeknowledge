# Insert Sketch desktop walkthrough

Use a disposable copy of a fictional Notebook with two editable notes and a
desktop build containing both sketch IPC commands. Record the OS, WebView and
input hardware used.

1. Open one note in **Edit Source**. Place the caret in its Markdown and choose
   **Insert Sketch**. In **Pen only**, draw a light-to-heavy line and a dot.
   Try touch input and confirm it makes no marks. Switch to **Mouse or
   trackpad** and confirm the drawn line has fixed width.
2. Use the pen eraser where supported or **Erase stroke** to erase groups of
   ink. Exercise **Undo stroke** and **Redo stroke**. Interrupt a contact so
   the WebView reports pointer cancel or lost capture. Check that the visible
   stroke remains and a fresh stroke starts without connecting across the gap.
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

## Screenless Wacom on Fedora (not yet verified)

In [GNOME's Wacom Tablet settings](https://help.gnome.org/gnome-help/wacom-multi-monitor.html),
map the tablet to the single monitor showing RuneKnowledge. Try a
light-to-heavy line in Xournal++ as a control, then repeat in **Pen only**
inside Insert Sketch. Check for varying width, not just a visible mark.
Try the hardware eraser if present, then **Erase stroke**. If Fedora's
WebKitGTK reports the stylus as a mouse, try **Mouse or trackpad** for
fixed-width input and record that pressure did not qualify. Record the
tablet model and results rather than assuming compatibility.
