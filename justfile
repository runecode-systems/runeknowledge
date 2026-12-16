export RUSTUP_AUTO_INSTALL := "0"
export CARGO_NET_OFFLINE := "true"

[private]
default:
    @just --list

# Verify local tools and the pinned Rust release.
preflight:
    #!/bin/sh
    set -eu
    for tool in rustc cargo git bash awk; do
        command -v "$tool" >/dev/null || {
            printf 'Missing %s on PATH. See README.md for local prerequisites.\n' "$tool" >&2
            exit 1
        }
    done

    rustc_version=$(rustc --version)
    cargo_version=$(cargo --version)
    case "$rustc_version / $cargo_version" in
        "rustc 1.97.1 ("*" / cargo 1.97.1 ("*) ;;
        *)
            printf 'Select Rust and Cargo 1.97.1 on PATH. Found %s and %s.\n' "$rustc_version" "$cargo_version" >&2
            exit 1
            ;;
    esac
    printf '%s\n' "$rustc_version" "$cargo_version"

    # Component version numbers differ from Rust's, but their compiler revision should match.
    revision=${rustc_version#*\(}
    revision=${revision%% *}
    for component in fmt clippy; do
        version=$(cargo "$component" --version) || {
            printf 'Add Cargo %s for Rust 1.97.1. See README.md.\n' "$component" >&2
            exit 1
        }
        case "$version" in
            *"($revision"*) printf '%s\n' "$version" ;;
            *)
                printf 'Use Cargo %s from the Rust 1.97.1 toolchain. Found %s.\n' "$component" "$version" >&2
                exit 1
                ;;
        esac
    done

# Apply Rust formatting.
fmt:
    cargo fmt --all

# Check Rust formatting.
fmt-check:
    cargo fmt --all -- --check

# Typecheck all Cargo targets.
typecheck:
    cargo check --locked --offline --all-targets

# Run Clippy on all Cargo targets with warnings denied.
lint:
    cargo clippy --locked --offline --all-targets -- -D warnings

# Run the Cargo test suite.
test:
    cargo test --locked --offline

# Report production Rust files that warrant a size review.
size:
    #!/usr/bin/env bash
    set -euo pipefail
    git ls-files -z -- ':(glob)src/**/*.rs' |
        while IFS= read -r -d '' path; do
            case "$path" in
                */tests.rs|*/tests/*|*/generated/*|*.generated.rs|*/fixtures/*) continue ;;
            esac
            [[ -f "$path" && ! -L "$path" ]] || continue
            lines=$(awk 'END { print NR }' < "$path")
            if (( lines >= 650 )); then
                printf '%s (%s lines): split or document why it stays together\n' "$path" "$lines"
            elif (( lines >= 400 )); then
                printf '%s (%s lines): review cohesion\n' "$path" "$lines"
            fi
        done

# Run the local quality gates and size advisory.
quality: preflight fmt-check typecheck lint test size
