#!/bin/sh
# Builds the binary and the package for the tests and for installing by hand:
# dist/luci-app-topologifi-<version>.apk and the .ipk (aarch64_cortex-a53).
# usage: sh tools/package.sh [package release number]
set -eu
cd "$(dirname "$0")/.."
sh tools/build.sh
docker run --rm -v "$PWD:/src:ro" -v "$PWD/dist:/out" -e PKG_RELEASE="${1:-1}" alpine:3.25 \
	sh /src/tools/build-feed.sh /out/topologifi /out/feed
cp dist/feed/apk/aarch64_cortex-a53/*.apk dist/feed/opkg/aarch64_cortex-a53/*.ipk dist/
ls -l dist/*.apk dist/*.ipk
