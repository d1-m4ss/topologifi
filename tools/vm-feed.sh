#!/bin/sh
# The package feed from the user's side, in an OpenWrt container: a feed signed
# with a throwaway key, get.sh, an update to a newer release, removal, and an
# index signed with a foreign key being refused.
# usage: sh tools/vm-feed.sh [x86_64]     (builds what it needs; removes its container)
set -eu
cd "$(dirname "$0")/.."
case "${1:-aarch64}" in
	aarch64) platform=linux/aarch64_generic image=openwrt/rootfs:armsr-armv8-25.12.6 more="" ;;
	x86_64) platform=linux/amd64 image=openwrt/rootfs:x86-64-25.12.6 more="-e X86_64_BINARY=/src/dist/topologifi-x86_64" ;;
	*) echo "usage: sh tools/vm-feed.sh [x86_64]" >&2; exit 2 ;;
esac
sh tools/build.sh >/dev/null
[ "${1:-aarch64}" = aarch64 ] || sh tools/build.sh x86_64 >/dev/null
work=$(mktemp -d "${TMPDIR:-/tmp}/topologifi-feed.XXXXXX")
trap 'docker rm -f topologifi-feed >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
mkdir -p "$work/key" "$work/other"
for k in key other; do
	docker run --rm -v "$work/$k:/key" alpine:3.25 sh -c \
		'apk add -q openssl && openssl ecparam -name prime256v1 -genkey -noout -out /key/key.pem'
done
build() { # directory release key
	mkdir -p "$work/$1"
	docker run --rm -v "$PWD:/src:ro" -v "$work/$1:/out" -v "$work/$3:/key:ro" -e PKG_RELEASE="$2" $more alpine:3.25 \
		sh /src/tools/build-feed.sh /src/dist/topologifi /out /key/key.pem
}
build v1 1 key
build v2 2 key
build bad 3 other

fail=0
vm() { docker exec topologifi-feed sh -c "$1"; }
check() { # description, command run in the container
	if vm "$2" >/dev/null 2>&1; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}
docker rm -f topologifi-feed >/dev/null 2>&1 || true
docker run -d --name topologifi-feed --privileged --platform "$platform" "$image" sleep 3600 >/dev/null
docker cp get.sh topologifi-feed:/root/get.sh
for d in v1 v2 bad; do docker cp "$work/$d" "topologifi-feed:/root/$d"; done
# the web server of the container plays the part of GitHub Pages
vm 'mkdir -p /var/lock /var/run /srv; apk update >/dev/null 2>&1 || { sleep 10; apk update >/dev/null 2>&1; }
cp -r /root/v1 /srv/feed; uhttpd -p 127.0.0.1:8000 -h /srv'
published() { vm "rm -rf /srv/feed && cp -r /root/$1 /srv/feed"; }
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
installed() { echo "apk list --installed 2>/dev/null | grep -q '^luci-app-topologifi-$version-r$1 '"; }

check "get.sh adds the feed and installs" 'cp /root/get.sh /tmp/get.sh && TOPOLOGIFI_FEED=http://127.0.0.1:8000/feed sh /tmp/get.sh && [ ! -e /tmp/get.sh ]'
check "release 1 is installed" "$(installed 1)"
check "the plugin answers" '/usr/libexec/rpcd/topologifi list | grep -q render'
check "get.sh run again adds no second line" 'TOPOLOGIFI_FEED=http://127.0.0.1:8000/feed sh /root/get.sh && [ "$(grep -c /feed/apk/ /etc/apk/repositories.d/customfeeds.list)" = 1 ]'
published v2
check "apk update and upgrade bring release 2" 'apk update >/dev/null 2>&1; apk upgrade luci-app-topologifi && '"$(installed 2)"
published bad
check "an index signed by someone else is refused" 'apk update >/tmp/bad.log 2>&1; apk upgrade luci-app-topologifi; grep -qiE "untrusted|signature" /tmp/bad.log && '"$(installed 2)"
published v2
check "removal" 'echo Example > /etc/topologifi.provider; apk del luci-app-topologifi && [ ! -e /usr/libexec/rpcd/topologifi ]'
check "nothing of it is left in /etc" '[ ! -e /etc/topologifi.provider ]'
check "installs again from the feed" 'apk update >/dev/null 2>&1; apk add luci-app-topologifi && '"$(installed 2)"

[ "$fail" = 0 ] && echo "DONE PASS" || echo "DONE FAIL"
exit "$fail"
