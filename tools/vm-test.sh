#!/bin/sh
# End-to-end test of the built package in an OpenWrt container (Docker/OrbStack).
# usage: sh tools/vm-test.sh        (after tools/package.sh)
# The container keeps running with LuCI on http://127.0.0.1:8099 ;
# remove it with: docker rm -f topologifi-vm
set -eu
cd "$(dirname "$0")/.."
apk="$(ls -t dist/luci-app-topologifi-*.apk | head -n1)"
docker rm -f topologifi-vm >/dev/null 2>&1 || true
docker run -d --name topologifi-vm --privileged --platform linux/aarch64_generic -p 127.0.0.1:8099:80 \
	-v "$PWD/tools:/t:ro" -v "$PWD/$apk:/pkg.apk:ro" openwrt/rootfs:armsr-armv8-25.12.6 sleep 86400 >/dev/null
docker exec topologifi-vm sh /t/vm-inner.sh
