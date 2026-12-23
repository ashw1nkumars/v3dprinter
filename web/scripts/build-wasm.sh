#!/usr/bin/env bash
# Build the WASM module and its JS bindings into web/src/wasm.
set -euo pipefail
cd "$(dirname "$0")/../.."
cargo build -p v3d-wasm --release --target wasm32-unknown-unknown
target="${CARGO_TARGET_DIR:-target}"
wasm-bindgen --target web --out-dir web/src/wasm "$target/wasm32-unknown-unknown/release/v3d_wasm.wasm"
