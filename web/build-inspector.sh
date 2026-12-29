#!/bin/sh
set -eu
cd "$(dirname "$0")"
# Scrub local paths in Rust panic locations, including dependency sources.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=local --remap-path-prefix=$(cd .. && pwd)=workspace"
cargo build --manifest-path ../crates/s2-formats/Cargo.toml --target-dir ../target --release --lib --target wasm32-unknown-unknown
mkdir -p public
cp ../target/wasm32-unknown-unknown/release/s2_formats.wasm public/inspector.wasm
