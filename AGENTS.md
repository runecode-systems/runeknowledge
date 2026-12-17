# Working in RuneKnowledge

## Repository layout

- [src/](src/) contains the Rust library and the `rkn` CLI in `src/main.rs`.
- [tests/](tests/) contains integration tests that exercise the CLI.
- [examples/](examples/) contains fictional notebooks and prototype fixtures.
- [CLI usage](docs/cli/README.md) documents existing command behavior.
- [Manual tests](docs/manual-tests/README.md) provides reproducible fixture checks.
- [Roadmap](docs/roadmap/overview.md) describes product scope and planned work.
  Use the [architecture](docs/roadmap/01-architecture.md) and
  [delivery and verification](docs/roadmap/08-delivery-verification.md) for design context.

## Local checks

Use the pinned Rust and Cargo 1.97.1 tools and the existing offline inputs.
See [local prerequisites](CONTRIBUTING.md#local-prerequisites). Run from the
repository root.

```sh
cargo build --locked --offline --bin rkn
just quality
```

Use `just fmt-check`, `just typecheck`, `just lint`, and `just test` to run
individual gates. Run focused manual checks for affected CLI behavior and
name the platform you verified. Use fictional fixtures and a fresh disposable
copy for any check that writes files.

## Product and filesystem invariants

- Keep core workflows local-first and usable offline. Markdown is canonical.
  Keep original media and sketches intact and independently usable.
- Treat indexes as disposable derived state that can be rebuilt from Markdown.
- Constrain read-only inspection to the requested Notebook or collection.
  Fail closed when scope, freshness, or identity is uncertain. Follow each
  command's documented output contract for incomplete inspection.
- For writes, check the expected revision and full original bytes where
  applicable. Preserve bytes outside the edit. Reread canonical Markdown
  before retrying a write with an uncertain outcome.

## Review and handoff

Keep diffs narrow and use comments to explain constraints or failure modes
that the code alone would leave unclear. Keep CI and dependencies as they are
unless the task calls for a change. Follow the [DCO sign-off
instructions](CONTRIBUTING.md#developer-certificate-of-origin-required).
The PR owner merges.
