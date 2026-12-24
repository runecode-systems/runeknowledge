# RuneKnowledge

<img src="assets/branding/runeknowledge-icon.svg" alt="RuneKnowledge icon" width="96">

RuneKnowledge is a local-first knowledge workspace designed to connect notes,
sketches, recordings, and decisions so you can trace a decision back to its
sources.

The design keeps notes in Markdown alongside original media and sketches in
standard formats. That way, you can read your notes and open or play the
originals with ordinary tools, even after uninstalling RuneKnowledge.

## v0.1 target and status

The v0.0.3 developer preview includes the `rkn` CLI and a source-build desktop
app for macOS and Fedora. Both work locally without an account, server, or AI
model. This is an early preview, not the v0.1 release. Start with a disposable
Notebook. See the [v0.0.3 preview notes](docs/releases/v0.0.3.md) for build
instructions, what to try, and known limits.

## Experimental CLI (from source)

The `rkn` developer preview works with existing Markdown directories. The
full v0.1 headless CLI is planned.

Use Rust and Cargo 1.97.1 with the locked dependencies available offline.
On macOS arm64, the build also needs a local C compiler. See
[local prerequisites](CONTRIBUTING.md#local-prerequisites) for the review tools.

From the checkout, build the CLI and inspect the [fictional notebook](examples/).

```sh
cargo build --locked --offline --bin rkn
notebook="$(pwd -P)/examples"
target/debug/rkn list "$notebook"
target/debug/rkn read "$notebook" 'Projects/Atlas/Meeting notes.md'
```

### Try collection-scoped resolution

Follow the [collection-scoped resolution smoke test](docs/manual-tests/collection-resolution.md).

## Documentation

- [CLI usage](docs/cli/README.md)
- [Manual tests](docs/manual-tests/README.md)
- [Contributing and local quality checks](CONTRIBUTING.md)
- [Roadmap](docs/roadmap/overview.md)
- [Product scope](docs/roadmap/00-product-scope.md)
- [Architecture](docs/roadmap/01-architecture.md)
- [Delivery and verification](docs/roadmap/08-delivery-verification.md)

## License

RuneKnowledge is licensed under the [Apache License, Version 2.0](LICENSE).
