#!/bin/sh
# Builds the static binary in Docker: aarch64 (native on an arm64 host) or x86_64.
# usage: sh tools/build.sh [aarch64|x86_64]
# Output: dist/topologifi (aarch64) or dist/topologifi-x86_64. On a host of the
# other kind the build runs under emulation, which is slower but gives the same file.
set -eu
cd "$(dirname "$0")/.."
mkdir -p dist
case "${1:-aarch64}" in
	aarch64) platform=linux/arm64 name=topologifi ;;
	x86_64) platform=linux/amd64 name=topologifi-x86_64 ;;
	*) echo "usage: sh tools/build.sh [aarch64|x86_64]" >&2; exit 2 ;;
esac
docker run --rm --platform "$platform" -v "$PWD:/src" -v topologifi-cargo:/usr/local/cargo/registry \
	-v "topologifi-target-${1:-aarch64}:/target" -e CARGO_TARGET_DIR=/target -w /src rust:alpine sh -c \
	"cargo build --release --locked && cp /target/release/topologifi dist/$name"
ls -l "dist/$name"
