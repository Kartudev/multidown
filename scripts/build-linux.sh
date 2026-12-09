#!/usr/bin/env bash
# Compila multidown para Linux x86_64 contra glibc 2.31, para que corra en casi cualquier distribución.
# Necesita Rust y cargo-zigbuild:  pip install ziglang cargo-zigbuild
set -euo pipefail
cd "$(dirname "$0")/.."
rustup target add x86_64-unknown-linux-gnu
export CARGO_ENCODED_RUSTFLAGS="$(printf '%s\x1f%s\x1f%s' "--remap-path-prefix=$HOME=~" "--remap-path-prefix=$PWD=." '-Cstrip=symbols')"
cargo zigbuild --release --target x86_64-unknown-linux-gnu.2.31
install -D target/x86_64-unknown-linux-gnu/release/multidown dist/multidown-linux-x86_64
(cd dist && sha256sum -b multidown-linux-x86_64)
