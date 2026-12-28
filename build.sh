#!/bin/bash
# Builds web/anymanual.wasm, then the program (which holds the page and the wasm).
set -e; cd "$(dirname "$0")"
CARGO_PROFILE_RELEASE_OPT_LEVEL=s cargo rustc -q --release --lib --target wasm32-unknown-unknown --crate-type cdylib
cp target/wasm32-unknown-unknown/release/anymanual.wasm web/
cargo build -q --release
ls -la web/anymanual.wasm target/release/anymanual* | grep -E "wasm|exe$|anymanual$" | awk '{print $5, $NF}'
