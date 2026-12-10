# pathfinder-tui task runner. Run `just` for the menu or `just --choose` to pick a recipe.

[private]
default:
    @just --list

# Install pafi into ~/.local/bin and print its version
sync:
    cargo install --path . --root "$HOME/.local" --bin pafi
    "$HOME/.local/bin/pafi" --version

# Install pafi into ~/.cargo/bin with locked dependency versions
install:
    cargo install --locked --path . --bin pafi

# Run pafi from this checkout, for example: just run --lang en ~/src
run *args:
    cargo run --release --bin pafi -- {{args}}

# Check formatting, run tests, then clippy with warnings as errors
check: fmt-check test lint

# Run the test suite
test:
    cargo test

# Run clippy on all targets with warnings as errors
lint:
    cargo clippy --all-targets -- -D warnings

# Format the code
fmt:
    cargo fmt

# Fail if the code is not formatted
fmt-check:
    cargo fmt --check

# Build a debug binary
build:
    cargo build

# Build an optimized binary at target/release/pafi
build-release:
    cargo build --release

# Regenerate the README diagram SVGs (set ARCHIFY to the archify skill directory)
readme-diagrams:
    utils/readme-diagrams.sh

# Remove build output
clean:
    cargo clean
