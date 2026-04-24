#!/usr/bin/env sh
set -eu

echo "Building toki CLI..."
cargo build --release -p cli
mkdir -p "$HOME/.local/bin"
cp target/release/cli "$HOME/.local/bin/toki"
echo "Installed to $HOME/.local/bin/toki"
