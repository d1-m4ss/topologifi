#!/bin/sh
# The OpenWrt 24.10 feed from the user's side, in a container: a feed signed with
# a throwaway key, get.sh, the page's calls, an update to a newer release,
# removal, and an index signed with a foreign key being refused.
# usage: sh tools/vm-opkg.sh [x86_64]     (builds what it needs; removes its container
# unless KEEP=1, which leaves LuCI on http://127.0.0.1:8098, root / topologifi-test)
set -eu
cd "$(dirname "$0")/.."
case "${1:-aarch64}" in
	aarch64) platform=linux/aarch64_generic image=openwrt/rootfs:armsr-armv8-24.10.4 more="" ;;
	x86_64) platform=linux/amd64 image=openwrt/rootfs:x86-64-24.10.4 more="-e X86_64_BINARY=/src/dist/topologifi-x86_64" ;;
	*) echo "usage: sh tools/vm-opkg.sh [x86_64]" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
sh tools/build.sh >/dev/null
[ "${1:-aarch64}" = aarch64 ] || sh tools/build.sh x86_64 >/dev/null
work=$(mktemp -d "${TMPDIR:-/tmp}/topologifi-opkg.XXXXXX")
trap '[ "${KEEP:-}" = 1 ] || docker rm -f topologifi-opkg >/dev/null 2>&1 || true; rm -rf "$work"' EXIT
mkdir -p "$work/key" "$work/other"
for k in key other; do
	docker run --rm --platform "$platform" --network none -v "$work/$k:/key" "$image" \
		usign -G -s /key/opkg.key -p /key/opkg.pub
done
build() { # directory release key
	mkdir -p "$work/$1"
	docker run --rm -v "$PWD:/src:ro" -v "$work/$1:/out" -v "$work/$3:/key:ro" -e PKG_RELEASE="$2" -e OPKG_PUB=/key/opkg.pub $more alpine:3.25 \
		sh /src/tools/build-feed.sh /src/dist/topologifi /out >/dev/null
	docker run --rm --platform "$platform" --network none -v "$PWD/tools:/t:ro" -v "$work/$1:/out" -v "$work/$3:/key:ro" "$image" \
		sh /t/sign-opkg.sh /out /key/opkg.key
}
build v1 1 key
build v2 2 key
build bad 3 other

fail=0
vm() { docker exec topologifi-opkg sh -c "$1"; }
check() { # description, command run in the container
	if vm "$2" >/dev/null 2>&1; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}
docker rm -f topologifi-opkg >/dev/null 2>&1 || true
docker run -d --name topologifi-opkg --privileged --platform "$platform" -p 127.0.0.1:8098:80 "$image" sleep 3600 >/dev/null
docker cp get.sh topologifi-opkg:/root/get.sh
for d in v1 v2 bad; do docker cp "$work/$d" "topologifi-opkg:/root/$d"; done
# no procd here; a second web server plays the part of GitHub Pages
vm 'mkdir -p /var/lock /var/run/ubus /var/log /srv
opkg update >/dev/null 2>&1 || { sleep 10; opkg update >/dev/null 2>&1; }
printf "%s\n%s\n" topologifi-test topologifi-test | passwd root >/dev/null 2>&1
for f in /etc/uci-defaults/*luci*; do sh "$f" >/dev/null 2>&1; done
ubusd >/var/log/ubusd.log 2>&1 &
sleep 1
rpcd >/var/log/rpcd.log 2>&1 &
uhttpd -p 127.0.0.1:8000 -h /srv
uhttpd -f -h /www -p 0.0.0.0:80 -x /cgi-bin -u /ubus -U /var/run/ubus/ubus.sock >/var/log/uhttpd.log 2>&1 &
cp -r /root/v1 /srv/feed'
docker exec -i topologifi-opkg sh <<'STANDIN'
# LuCI's templates ask procd for "system board"; stand in for it
opkg install ucode-mod-uloop >/dev/null 2>&1
cat > /tmp/system.uc <<END
import * as ubus from "ubus";
import * as uloop from "uloop";
uloop.init();
ubus.connect().publish("system", {
	board: { call: () => ({ hostname: "OpenWrt", model: "test container", release: { distribution: "OpenWrt", version: "24.10.4" } }) },
	info: { call: () => ({ localtime: time(), uptime: 100, load: [ 0, 0, 0 ], memory: { total: 1, free: 1 } }) }
});
uloop.run();
END
ucode /tmp/system.uc >/var/log/system.log 2>&1 &
STANDIN
published() { vm "rm -rf /srv/feed && cp -r /root/$1 /srv/feed"; }
installed() { echo "opkg list-installed | grep -qx 'luci-app-topologifi - $version-r$1'"; }
# without procd 'init.d/rpcd reload' reaches nothing, so do what it does
reload='kill -HUP $(pidof rpcd); sleep 2'
run='TOPOLOGIFI_FEED=http://127.0.0.1:8000/feed'

check "get.sh adds the feed and installs" "cp /root/get.sh /tmp/get.sh && $run sh /tmp/get.sh && [ ! -e /tmp/get.sh ]"
check "release 1 is installed" "$(installed 1)"
check "the signature was checked" 'grep -q "^option check_signature" /etc/opkg.conf && opkg update 2>&1 | grep -A2 "opkg-lists/topologifi$" | grep -q "Signature check passed"'
check "rpcd offers the plugin" "$reload; ubus -v list topologifi | grep -q known"
check "the map is drawn" "ubus call topologifi render '{}' | grep -q tp-svg"
check "the page of the plugin is served" "REQUEST_METHOD=GET PATH_INFO=/admin/status/topologifi SCRIPT_NAME=/cgi-bin/luci /www/cgi-bin/luci 2>&1 | grep -q luci_password"
check "the licence is installed" '[ -s /usr/share/licenses/luci-app-topologifi/NOTICE ]'
check "sysupgrade keeps the feed key" 'key=$(grep /etc/opkg/keys/ /lib/upgrade/keep.d/luci-app-topologifi) && [ -s "$key" ]'
check "get.sh run again adds no second line" "$run sh /root/get.sh && [ \"\$(grep -c '^src/gz topologifi ' /etc/opkg/customfeeds.conf)\" = 1 ]"
published v2
check "opkg update and upgrade bring release 2" "echo Example > /etc/topologifi.provider; opkg update >/dev/null 2>&1; opkg upgrade luci-app-topologifi && $(installed 2)"
check "an upgrade forgets nothing" 'grep -qx Example /etc/topologifi.provider'
published bad
check "an index signed by someone else is refused" "opkg update >/tmp/bad.log 2>&1; opkg upgrade luci-app-topologifi; grep -q 'Signature check failed' /tmp/bad.log && $(installed 2)"
published v2
check "removal" 'opkg remove luci-app-topologifi && [ ! -e /usr/libexec/rpcd/topologifi ]'
check "nothing of it is left in /etc" '[ ! -e /etc/topologifi.provider ]'
check "installs again from the feed" "opkg update >/dev/null 2>&1; opkg install luci-app-topologifi && $(installed 2) && $reload"

[ "$fail" = 0 ] && echo "DONE PASS" || echo "DONE FAIL"
exit "$fail"
