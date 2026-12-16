#!/bin/sh
# Use a disposable workspace so ordinary arena builds never require the NES repository.
set -eu
root=$(pwd)
host=$(cd "${1:-target/rae}" && pwd)
test -f "$host/platforms/nes/Cargo.toml"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Cargo can otherwise resolve the nested CI checkout against the arena root.
mkdir -p "$tmp/emulator" "$tmp/experiment/src"
cp -R "$host/Cargo.toml" "$host/crates" "$host/platforms" "$tmp/emulator/"
host="$tmp/emulator"
cp "tests/${2:-paired}.rs" "$tmp/experiment/src/main.rs"
cp tests/field_data.rs tests/fusion.rs tests/visual.rs tests/relay.rs "$tmp/experiment/src/"
cat > "$tmp/experiment/Cargo.toml" <<TOML
[workspace]

[package]
name = "paired-experiment"
version = "0.0.0"
edition = "2021"
publish = false

[dependencies]
serde_json = "1"
rae-host = { path = '$host/crates/host' }
rae-nes = { path = '$host/platforms/nes' }
arena-environment = { path = '$root/crates/environment' }
arena-protocol = { path = '$root/crates/protocol' }
arena-referee = { path = '$root/crates/referee' }
arena-results = { path = '$root/crates/results' }
arena-runtime = { path = '$root/crates/runtime' }
arena-training = { path = '$root/crates/training' }
TOML
cargo run --offline --release --manifest-path "$tmp/experiment/Cargo.toml"
