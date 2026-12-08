#!/bin/sh
# Builds the static aarch64 binary in Docker (on an arm64 host this is a native
# build, no cross toolchain needed). Output: dist/topologifi
set -eu
cd "$(dirname "$0")/.."
mkdir -p dist
docker run --rm --platform linux/arm64 -v "$PWD:/src" -v topologifi-cargo:/usr/local/cargo/registry \
	-v topologifi-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:alpine sh -c \
	'cargo build --release --locked && cp /target/release/topologifi dist/topologifi'
ls -l dist/topologifi
