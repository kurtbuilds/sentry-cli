set next

# List available recipes
default:
    @just --list

# Install the `sentry` binary into ~/.cargo/bin
install:
    cargo install --path . --locked

# Build a debug binary
build:
    cargo build

# Run the CLI, e.g. `just run list`
run *args:
    cargo run -- {{ args }}

# Type-check, lint, and verify formatting
check:
    cargo fmt --check
    cargo clippy --all-targets -- -D warnings

# Format the code
fmt:
    cargo fmt

# Run tests
test:
    cargo test
