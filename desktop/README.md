# RuneKnowledge desktop

A read-only Markdown Notebook browser for macOS and Fedora. The native picker
selects the Notebook root. The shared Vue UI receives a folder label, an opaque
session, the listed relative paths, and a count of skipped entries. Rust handles
both commands and calls the existing RuneKnowledge library directly.

The reader groups notes by their exact relative paths. **Read** previews
headings, paragraphs, flat lists, quotes and fenced code. It displays inline
syntax and frontmatter as text. Ambiguous blocks can fall back to a literal
preview. Previews are bounded to 256 KiB of UTF-8, 4,000 lines and 2,000 blocks.
**Source** displays the original Markdown string as selectable text. Neither
view opens links or loads embedded files.

Use stable, trusted local folders. The adapter checks the selected directory's
device and inode around list and read operations. The core's path-based checks
have limits under deliberate concurrent replacement or nested mount traversal.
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
npm ci --offline --no-audit --no-fund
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

With the existing desktop dependencies available, run the headless reader
checks from `desktop/` using Node 26.

```sh
node --test tests/reader.test.mjs
```

See the [macOS and Fedora smoke checklist](../docs/manual-tests/desktop-notebook.md).

## Toolchain choices

Dependency versions are recorded in the desktop lockfiles. This slice uses Tauri 2, Vue 3, Vite 8 and rfd 0.18. Rust 1.97.1 remains the pinned baseline for the repository quality gate; newer Rust is tested separately. The current Node LTS is recommended for desktop development.

TypeScript 7.1.2 is stable but incompatible with the current Vue type checker: it no longer exposes the JavaScript compiler entry point that vue-tsc 3.4.3 uses. Keep TypeScript on the newest verified compatible 6.x release until vue-tsc supports the native compiler.
