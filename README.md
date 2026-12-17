# RuneKnowledge

RuneKnowledge is a local-first knowledge workspace designed to connect notes,
sketches, recordings, and decisions so you can trace a decision back to its
sources.

The design keeps notes in Markdown alongside original media and sketches in
standard formats. That way, you can read your notes and open or play the
originals with ordinary tools, even after uninstalling RuneKnowledge.

## v0.1 target and status

The first planned release is a standalone desktop app with offline capture,
editing, search, and recovery that require no account, server, or AI model.
RuneKnowledge is in early development. There is no public release yet.

## Experimental CLI (from source)

The `rkn` v0.0.1 developer preview works with existing Markdown directories.
See the [source preview notes](docs/releases/v0.0.1.md). The full v0.1 headless
CLI is planned.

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
