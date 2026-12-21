#!/usr/bin/env bash
# Writes licenses/rust-crates.html: every Rust crate the app is built with, and its license text.
# Run it when the dependencies change. Needs cargo-about: cargo install --locked cargo-about
set -euo pipefail
repo=$(cd "$(dirname "$0")/.." && pwd)
cd "$repo"
cargo about generate --workspace --config packaging/about.toml packaging/about.hbs -o licenses/rust-crates.html
echo "wrote licenses/rust-crates.html"
