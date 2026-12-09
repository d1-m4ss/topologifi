#!/bin/sh
# End-to-end test of the built package in an OpenWrt container (Docker/OrbStack).
# usage: sh tools/vm-test.sh [x86_64]       (after tools/package.sh, X86_64=1 for x86_64)
# The container keeps running with LuCI on http://127.0.0.1:8099 ;
# remove it with: docker rm -f topologifi-vm
set -eu
cd "$(dirname "$0")/.."
case "${1:-aarch64}" in
	aarch64)
		platform=linux/aarch64_generic image=openwrt/rootfs:armsr-armv8-25.12.6 arch=aarch64_cortex-a53
		apk="$(ls -t dist/luci-app-topologifi-*.apk | grep -v _x86_64 | head -n1)" ;;
	x86_64)
		platform=linux/amd64 image=openwrt/rootfs:x86-64-25.12.6 arch=x86_64
		apk="$(ls -t dist/luci-app-topologifi-*_x86_64.apk | head -n1)" ;;
	*) echo "usage: sh tools/vm-test.sh [x86_64]" >&2; exit 2 ;;
esac
docker rm -f topologifi-vm >/dev/null 2>&1 || true
docker run -d --name topologifi-vm --privileged --platform "$platform" -p 127.0.0.1:8099:80 \
	-v "$PWD/tools:/t:ro" -v "$PWD/$apk:/pkg.apk:ro" "$image" sleep 86400 >/dev/null
docker exec -e ARCH="$arch" topologifi-vm sh /t/vm-inner.sh
