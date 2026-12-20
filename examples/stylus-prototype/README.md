# Stylus scratch prototype

This standalone workbench uses synthetic sketches and runs offline. Pen input is
the default. Choose **Mouse** for a mouse or trackpad. Touch makes no marks in
either mode. Touch gestures on the drawing surface are reserved so the browser
can deliver pen input. Scroll outside that surface as usual.

From the repository root, serve only this example on loopback:

```sh
python3 -m http.server 8765 --bind 127.0.0.1 --directory examples/stylus-prototype
```

Open <http://127.0.0.1:8765/> and use Ctrl+C in the server terminal when done.
Run the pure model and codec checks from the repository root:

```sh
node --test examples/stylus-prototype/ink.test.mjs
git diff --check
```

## Fedora Yoga walkthrough

Use the native browser with the actual Yoga pen. Record the Fedora version,
browser and version, and pen model alongside what you observe.

First draw one light-to-heavy line in Xournal++ as a control, then repeat
the same motion in the prototype. Count visible width variation, not merely
a visible mark: a browser without pressure support can
[report a constant 0.5 while the pen is active](https://www.w3.org/TR/pointerevents3/#pointerevent-interface).
If only Xournal++ varies, report that distinction.

| Check | Action and expected result |
| --- | --- |
| Pressure and dots | Draw a light-to-heavy line, a quick dot and small letters. The line changes width if the browser exposes varying pressure, and the dot and lettering are visible. Switch to **Mouse** and confirm its line has a fixed width. |
| Eraser | With **Draw** selected, start contact with the eraser end or supported eraser button if present. It should remove entire groups where the eraser passes when reported as the standard button. Repeat with **Erase stroke** selected. |
| Palm and scrolling | In **Pen only**, try a finger and rest a palm while writing. Check for stray marks and pen interruptions. Try touch scrolling above or below the surface on a short or narrow viewport. |
| Resize | Draw near two corners, then resize or rotate the viewport. The art keeps its proportions and position in the document. Draw over a previous point to check alignment. |
| Interruption | During contact, switch windows or rotate to interrupt. Where the browser emits cancel or loses pointer capture, verify that the status reports it. Visible work remains and the next contact starts a separate stroke, with no line across the gap. |
| Undo and redo | Draw two groups and erase across both in one gesture. Undo restores both, redo removes both, and undo followed by a new stroke clears redo. |
| SVG portability | Save into a disposable location. View the original in an ordinary SVG viewer. Use **Open SVG** to reopen that file and erase, undo or add strokes. Save again and confirm the original is still available. Alter whitespace in a disposable copy, then open it. The page should refuse it and preserve the sketch. |

## Limits

The scratch session lives in memory. Downloads and file selection are explicit.
Reopen accepts the exact SVG bytes emitted by the prototype. SVG editor resaves
and other SVG dialects are refused. The file contains one filled path per
stroke and a versioned numeric array of coordinates and widths. Reopen
regenerates paths from those values. Undo history stays in the current session.

The surface has a fixed 960 × 600 viewBox. Ink uses rounded samples and tapered
joins, with straight interpolation between samples. The eraser uses a fixed
document-space radius and allows a little extra near tapered segments. Pen
eraser selection is read at initial contact. Pens that do not expose a standard
eraser signal can use the onscreen eraser. Palm policy is filtering by browser
pointer type, so hardware palm handling and pen event delivery still depend on
the OS and browser.

Limits are 128 strokes, 1,024 points per stroke, 8,192 points total, 24 undo
steps, and 2 MiB per reopened file. The prototype has no notebook integration.
