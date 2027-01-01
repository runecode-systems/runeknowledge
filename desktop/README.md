# RuneKnowledge desktop

A Markdown Notebook browser and source editor for macOS and Fedora. The native picker
selects the Notebook root. The shared Vue UI receives a folder label, an opaque
session, the listed relative paths, and a count of skipped entries. Rust handles
Notebook commands and calls the existing RuneKnowledge library directly.

The sidebar starts in **All notes**, grouped in listing order by exact relative
path. **Browse folders** starts at the Notebook root and shows immediate child
folders and direct notes. **Up** goes to the parent, and **Show containing
folder** reveals the selected note's folder without reopening the note. Folder
navigation uses the paths from the current Notebook inspection and preserves
the open note, view and scroll position. Reopening a Notebook refreshes the
listing and returns to **All notes**. Drag the divider to resize the sidebar
without selecting note text. You can also Tab to the divider and resize with
Left, Right, Home and End.

**Read** previews headings, paragraphs, flat lists, quotes and fenced code. It displays inline
syntax and frontmatter as text. Ambiguous blocks can fall back to a literal
preview. Previews are bounded to 256 KiB of UTF-8, 4,000 lines and 2,000 blocks.
**Source** displays the original Markdown string as selectable text. Neither
view opens links or loads embedded files.

**Search this Notebook** sits above the note panes and matches Markdown
contents, filenames (including the extension), and individual parent folder
names within the listed paths.
Desktop search and highlighting compare
individual Unicode scalars using locale-independent lowercase mappings and
preserve the original spelling. Punctuation and spaces are significant.
Matching uses no normalization, locale-specific rules or full case folding
(`ß` and `ss` are distinct). Ordinary CLI search remains case-sensitive, and
indexed CLI search still uses SQLite `unicode61`.

Results are ordered by exact relative path, then by line, with up to 50 rows.
Content matches show line numbers and excerpts. **Show source** jumps to the
verified line and highlights the phrase. When a note has no content match,
a matching filename or any matching parent folder produces one row. Filename
takes precedence if both match. **Open note** opens the verified note in Read
view. Folder matches return listed descendant notes, so empty folders produce
no rows. Both actions verify file identity, metadata and full contents.
**Back to results** restores the previous query and results. Use
**Search again** after a source change and reopen to include newly added paths.
The desktop scan bounds individual reads to 8 MiB, total input to 128 MiB
and navigation snapshots to 16 MiB. Skipped content is reported as incomplete.

Open notes appear as tabs labeled with their full Notebook-relative paths.
Switching notes preserves each open draft, including a draft awaiting a Save
reply or reread. A tab with an open draft is labeled and cannot be closed
until you finish with the draft. Clean tabs normally reread on selection.
Choose **⋯ → Split** on the current note and find the note you want to open
beside it. Each pane has its own **Edit Source**, live preview, and **Save**
controls. Command+S on macOS or Ctrl+S on Linux saves the focused editor.
Selecting the tab for the note already beside you focuses that pane.
**Close split** leaves its tab and any draft open so you can resume editing.
Use Tab to reach the split controls. On narrow windows the second pane stacks
below the first. Changing Notebooks clears the tabs and split after you finish
with any open drafts.

**Find backlinks** scans the current Notebook's listed files for relative
Markdown links to the open path. It uses the same supported link syntax as the
[CLI backlink scanner](../docs/cli/links.md#inspect-relative-markdown-backlinks).
A note ID is optional in the desktop flow. Rows show the source path and line
at scan time. Opening a row for a source already displayed beside the current
note focuses that pane without rereading it and preserves any open draft.
Rows for other sources open the note in the main pane and reuse its draft if
one is open. Refresh to recompute the rows, and reopen the Notebook to include
newly added paths. The scan
returns up to 50 lines and withholds results on incomplete inspection or
when its 16 MiB input budget is exhausted.

**Edit Source** and **Save** are available for eligible root and nested notes in
a fully inspected Notebook. The source editor shows a live preview using the
same text-only rendering rules as Read. Use Save, Command+S on macOS or Ctrl+S
on Fedora. Finish IME composition before switching notes or saving. The
Notebook picker and search stay locked while any draft is open. Folder
browsing pauses while a draft is visible in the main pane. Window close checks
for changes and pending writes in all tabs. Drafts live in memory. A save and its canonical reread stay
with the originating note when you switch away. The native adapter keeps up
to 32 recent editing snapshots. A revision that has fallen out of this cache
is rejected as stale. Reread the original and copy the draft before discarding
it if you want to apply its edits to the new on-disk revision.

In a source editor, **Commands** opens the Markdown palette. Use Command on
macOS or Ctrl on Fedora with these keys.

| Action | Keys |
| --- | --- |
| Open Commands | Shift+P |
| Set or toggle headings 1–6 | 1–6 |
| Bold | B |
| Bullet list | Shift+8 |
| Numbered list | Shift+7 |
| Checklist | Shift+9 |
| Link | K |
| Fenced code block | Shift+C |
| Undo / Redo | Z / Shift+Z |

Use Tab and Shift+Tab in the palette, Enter or Space to apply a command,
and Escape to return to the source selection. Each note keeps its own recent
Undo and Redo steps while its draft is open, including across tab changes
and split closure. A command or completed IME composition is one step.
Short runs of typing or deletion are grouped into single steps.
Finishing Save or discarding the draft clears its history. Undo and Redo
affect the draft text and selection, and a save conflict still requires
rereading or discarding the draft.

Save preserves LF or uniform CRLF, the original UTF-8 BOM, and untouched
whitespace. Mixed endings and
standalone carriage returns stay read-only. If the note changes on disk, the
draft remains available alongside the reread source. An uncertain save requires
rereading the original note before a retry. If a save acknowledgement is
missing for 10 seconds, the editor preserves the draft and reports the outcome
as unknown. A reread while a save is active reports that the Notebook is busy.
If a recovery reread publishes a new revision and its acknowledgement is also
lost, a later reread may leave retry blocked even when the original bytes are
still on disk. The draft remains available to copy.

The editor checkpoints committed edits, including Undo and Redo, in local
draft recovery storage. If automatic attempts end because storage is busy,
choose **Retry local draft** in the note's pane to retry its current recovery
copy. If the write could not be confirmed, keep the editor open or copy your
edits. Normal quit needs an acknowledged copy of the latest edits or a
finished edit. Only explicit **Save** writes editor changes to the Markdown
file. When reopening a note with a stored draft, choose
**Recover draft** if the original still matches. If the original changed,
choose **Review both versions** to open a copyable comparison with Save
disabled. **Discard saved draft** is available in either case. See the
[draft recovery walkthrough and storage details](../docs/manual-tests/desktop-draft-recovery.md).

Use stable, trusted local folders with cooperative writers. Desktop saves share
the Rust commit protocol and stage and replace files relative to the pinned
parent directory. The editor walks each component from the selected Notebook
descriptor with symlink following disabled and rechecks every pinned ancestor
before staging and before rename. A replacement directory or a symlink cannot
redirect the save to its contents. The filesystem can still race the final
check and rename if an external actor moves the pinned directory or modifies
or replaces the target concurrently. The rename is atomic and cannot compare
the target against the original as part of the replacement. A detected
detachment after rename requires recovery. The initial listing still uses
the core's path-based inspection, which has limits
under deliberate concurrent replacement or nested mount traversal.
Windows needs a portable filesystem boundary in the Unix-dependent core and
validation of directory identity, picker behavior, and WebView2.

## Prerequisites for a verification run

Use Rust and Cargo 1.97.1 and Node 22.12+ on the 22.x line, or Node 24+,
with npm. On Apple Silicon, use arm64 Node with arm64 npm dependencies.
Provision prerequisites and locked dependencies during a separately authorized
preparation step.

- macOS with WKWebView — check the Command Line Tools with `xcode-select -p`,
  and use `xcode-select --install` if they are missing.
- Fedora with WebKitGTK — install the desktop build prerequisites with
  `sudo dnf install gcc gcc-c++ make pkgconf-pkg-config webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel wayland-devel`.
  rfd 0.18 enables the XDG portal and Wayland by default. Its Wayland bindings
  use the `wayland-client` pkg-config module. For the picker, use a graphical
  login with `dbus-libs`, `xdg-desktop-portal`, and a matching portal backend,
  such as `xdg-desktop-portal-gtk` on a GTK desktop. Install `zenity` to test
  the fallback when the portal is unavailable. rfd reports dismissal and an
  unavailable dialog as no selection.

Before a Fedora build, confirm the toolchain and WebKitGTK are visible:

```sh
rustc --version
node --version
npm --version
pkg-config --modversion webkit2gtk-4.1 wayland-client
```

From `desktop/`, with the locked inputs available offline:

```sh
npm ci --offline --include=optional --no-audit --no-fund
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline
cargo build --manifest-path src-tauri/Cargo.toml --locked --offline --features tauri/custom-protocol
```

For manual smoke testing, run `./src-tauri/target/debug/runeknowledge-desktop`.
This uses the embedded Vite build. Run the root CLI regression gates separately
from the repository root with `cargo build --locked --offline --bin rkn` and
`just quality`.

## Verification

With the existing desktop dependencies available, run the headless renderer
checks from `desktop/` using Node 24 or later. Node 22.22.3 also works.
`reader.test.mjs` loads all renderer workflow suites.

```sh
node --test tests/reader.test.mjs
```

See the [macOS and Fedora smoke checklist](../docs/manual-tests/desktop-notebook.md).

## Toolchain choices

Dependency versions are recorded in the desktop lockfiles. This slice uses Tauri 2, Vue 3, Vite 8 and rfd 0.18. Rust 1.97.1 remains the pinned baseline for the repository quality gate; newer Rust is tested separately. The current Node LTS is recommended for desktop development.

TypeScript 7.1.2 is stable but incompatible with the current Vue type checker: it no longer exposes the JavaScript compiler entry point that vue-tsc 3.4.3 uses. Keep TypeScript on the newest verified compatible 6.x release until vue-tsc supports the native compiler.
