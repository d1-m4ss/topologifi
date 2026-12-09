#!/bin/sh
# Builds the binary and the package for the tests and for installing by hand:
# dist/luci-app-topologifi-<version>.apk and the .ipk (aarch64_cortex-a53).
# X86_64=1 builds the x86_64 ones too: dist/*_x86_64.apk and *_x86_64.ipk.
# usage: [X86_64=1] sh tools/package.sh [package release number]
set -eu
cd "$(dirname "$0")/.."
sh tools/build.sh
if [ -n "${X86_64:-}" ]; then
	sh tools/build.sh x86_64
	export_binary="-e X86_64_BINARY=/out/topologifi-x86_64"
fi
# shellcheck disable=SC2086
docker run --rm -v "$PWD:/src:ro" -v "$PWD/dist:/out" -e PKG_RELEASE="${1:-1}" ${export_binary:-} alpine:3.25 \
	sh /src/tools/build-feed.sh /out/topologifi /out/feed
cp dist/feed/apk/aarch64_cortex-a53/*.apk dist/feed/opkg/aarch64_cortex-a53/*.ipk dist/
if [ -n "${X86_64:-}" ]; then
	for f in dist/feed/apk/x86_64/*.apk; do cp "$f" "dist/$(basename "$f" .apk)_x86_64.apk"; done
	cp dist/feed/opkg/x86_64/*.ipk dist/
fi
ls -l dist/*.apk dist/*.ipk
