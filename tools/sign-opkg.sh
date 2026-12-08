#!/bin/sh
# Signs the opkg indexes. Runs inside an OpenWrt container (it has usign), which
# needs no network:
#   docker run --rm --network none -v "$PWD/tools:/t:ro" -v "$PWD/site:/out" \
#     -v /path/to/keydir:/key:ro openwrt/rootfs:x86-64-24.10.4 sh /t/sign-opkg.sh /out /key/opkg.key
set -eu
out=${1:?output directory} key=${2:?secret key}
for dir in "$out"/opkg/*; do
	usign -S -m "$dir/Packages" -s "$key" -x "$dir/Packages.sig"
done
# a key that does not match the published one would lock every router out
usign -V -m "$dir/Packages" -p "$out/topologifi-opkg.pub" -x "$dir/Packages.sig"
