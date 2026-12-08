#!/bin/sh
# Adds the Topologifi package feed to the router and installs the package:
#
#   wget -qO /tmp/get.sh https://raw.githubusercontent.com/d1-m4ss/topologifi/main/get.sh && sh /tmp/get.sh
#
# After that everything goes through apk:
#   update:  apk update && apk upgrade luci-app-topologifi
#   remove:  apk del luci-app-topologifi
# All in a function that runs after the whole file is read: a half downloaded
# script does nothing.
main() {
	feed=${TOPOLOGIFI_FEED:-https://d1-m4ss.github.io/topologifi}
	key=/etc/apk/keys/topologifi.pem
	list=/etc/apk/repositories.d/customfeeds.list
	[ -f /etc/openwrt_release ] || { echo "Run this on the OpenWrt router (ssh root@192.168.1.1)."; return 1; }
	. /etc/openwrt_release
	command -v apk >/dev/null || { echo "Topologifi needs OpenWrt 25.12 or newer (apk)."; return 1; }
	case "${DISTRIB_ARCH:-}" in
		aarch64_*) ;;
		*) echo "Topologifi is for aarch64 (ARM64) routers only; this one is ${DISTRIB_ARCH:-unknown}."; return 1 ;;
	esac

	echo "Adding the package feed ..."
	if ! wget -q -T 30 -O /tmp/topologifi-key.pem "$feed/topologifi.pem" ||
		! grep -q 'BEGIN PUBLIC KEY' /tmp/topologifi-key.pem; then
		echo "ERROR: could not download $feed/topologifi.pem (is the router online and does DNS work?)"
		rm -f /tmp/topologifi-key.pem
		return 1
	fi
	line=$feed/apk/$DISTRIB_ARCH/packages.adb
	# a feed line that does not work would make every later 'apk update' fail
	if ! wget -q -T 30 -O /dev/null "$line"; then
		echo "ERROR: no packages for $DISTRIB_ARCH at $line"
		rm -f /tmp/topologifi-key.pem
		return 1
	fi
	mkdir -p "${key%/*}" "${list%/*}" && mv /tmp/topologifi-key.pem "$key" && chmod 644 "$key" || return 1
	grep -qxF "$line" "$list" 2>/dev/null || echo "$line" >> "$list" || return 1

	# apk update fails if any feed can not be read, also one that has nothing to do with this package
	apk update || echo "WARNING: not every package feed could be read, trying to install anyway"
	# not 'apk add -u': that also upgrades the system packages it depends on
	apk add luci-app-topologifi && apk upgrade luci-app-topologifi || return 1
	echo "Done: open LuCI, Status -> Topology (log in again if the entry is missing)."
	case "$0" in /tmp/get.sh) rm -f "$0" ;; esac
	return 0
}
{ main "$@"; exit $?; }
