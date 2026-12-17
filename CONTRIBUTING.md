# Contributing to RuneKnowledge

RuneKnowledge is licensed under [Apache-2.0](LICENSE). Contributions are
submitted under the same license.

## Developer Certificate of Origin (required)

RuneKnowledge uses the [Developer Certificate of Origin 1.1](DCO) instead of a
contributor license agreement. Sign off each commit in your pull request under
your own name and email to certify that you have the right to submit the
contribution under the project's license.

```sh
git commit -s
```

The sign-off adds a `Signed-off-by:` line to the commit message. Only sign off
on contributions for which you can make the certification in the DCO.

## Local prerequisites

Use Rust and Cargo 1.97.1 with their rustfmt and Clippy components. If you
manage an existing 1.97.1 toolchain with rustup and need those components, add
them with `rustup component add --toolchain 1.97.1 rustfmt clippy`. Make the
toolchain available on `PATH`. Install Just separately through your usual
package manager (for example, `brew install just` on macOS). The recipes were
verified with Just 1.59.0 and use Git, Bash, and awk.

For the build, have the locked Cargo dependencies available offline.
On macOS arm64, bundled SQLite also requires a local C compiler.

## Local quality checks

Run from the checkout.

```sh
just --list
just preflight
just quality
```

`just quality` runs preflight, the format check, typechecking and strict
Clippy across all Cargo targets, the test suite, and the size advisory.
Run gates individually with `just fmt-check`, `just typecheck`, `just lint`,
or `just test`. Run `just fmt` when you want to apply formatting to source
files. Recipes use the installed tools and run Cargo offline, with the
lockfile enforced for typechecking, linting and tests. These checks are for
local Rust development and review.

For CLI walkthroughs and the opt-in SQLite proof, see the
[manual tests](docs/manual-tests/README.md).

## Review guidance

- Explain why the code takes an approach when a constraint, invariant or
  failure mode would be easy to miss. Let the code express the operation itself.
- Use `just size` to review cohesion from 400 lines and consider splitting
  or documenting why a file stays together from 650 lines. The advisory
  counts physical lines, including blanks and comments, in tracked Rust
  files under `src/`. It skips `tests.rs`, `*.generated.rs`, and files in
  `tests/`, `generated/`, or `fixtures/` directories.
