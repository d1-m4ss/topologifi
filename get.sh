#!/bin/sh
# Adds the Topologifi package feed to the router and installs the package:
#
#   wget -qO /tmp/get.sh https://raw.githubusercontent.com/d1-m4ss/topologifi/main/get.sh && sh /tmp/get.sh
#
# After that everything goes through the router's package manager:
#   OpenWrt 25.12+:  apk update && apk upgrade luci-app-topologifi
#                    apk del luci-app-topologifi
#   OpenWrt 24.10:   opkg update && opkg upgrade luci-app-topologifi
#                    opkg remove luci-app-topologifi
# All in a function that runs after the whole file is read: a half downloaded
# script does nothing.
fetch() { # url file
	wget -q -T 30 -O "$2" "$1" && return 0
	echo "ERROR: could not download $1 (is the router online and does DNS work?)"
	return 1
}

# OpenWrt 25.12 and newer
with_apk() {
	key=/etc/apk/keys/topologifi.pem
	list=/etc/apk/repositories.d/customfeeds.list
	fetch "$feed/topologifi.pem" /tmp/topologifi-key.pem || return 1
	grep -q 'BEGIN PUBLIC KEY' /tmp/topologifi-key.pem || { echo "ERROR: $feed/topologifi.pem is not a key"; return 1; }
	line=$feed/apk/$DISTRIB_ARCH/packages.adb
	# a feed line that does not work would make every later 'apk update' fail
	fetch "$line" /dev/null || { echo "ERROR: no packages for $DISTRIB_ARCH"; return 1; }
	mkdir -p "${key%/*}" "${list%/*}" && mv /tmp/topologifi-key.pem "$key" && chmod 644 "$key" || return 1
	grep -qxF "$line" "$list" 2>/dev/null || echo "$line" >> "$list" || return 1

	# apk update fails if any feed can not be read, also one that has nothing to do with this package
	apk update || echo "WARNING: not every package feed could be read, trying to install anyway"
	# not 'apk add -u': that also upgrades the system packages it depends on
	apk add luci-app-topologifi && apk upgrade luci-app-topologifi
}

# OpenWrt 24.10
with_opkg() {
	list=/etc/opkg/customfeeds.conf
	fetch "$feed/topologifi-opkg.pub" /tmp/topologifi-key.pub || return 1
	number=$(usign -F -p /tmp/topologifi-key.pub 2>/dev/null)
	[ -n "$number" ] || { echo "ERROR: $feed/topologifi-opkg.pub is not a key"; return 1; }
	url=$feed/opkg/$DISTRIB_ARCH
	fetch "$url/Packages.gz" /dev/null || { echo "ERROR: no packages for $DISTRIB_ARCH"; return 1; }
	mkdir -p /etc/opkg/keys && mv /tmp/topologifi-key.pub "/etc/opkg/keys/$number" && chmod 644 "/etc/opkg/keys/$number" || return 1
	grep -qxF "src/gz topologifi $url" "$list" 2>/dev/null || {
		# the file may not end in a newline
		[ -z "$(tail -c 1 "$list" 2>/dev/null)" ] || echo >> "$list"
		echo "src/gz topologifi $url" >> "$list"
	} || return 1

	opkg update || echo "WARNING: not every package feed could be read, trying to install anyway"
	# only this package is named: never 'upgrade' the system
	opkg install luci-app-topologifi && opkg upgrade luci-app-topologifi
}

main() {
	feed=${TOPOLOGIFI_FEED:-https://d1-m4ss.github.io/topologifi}
	[ -f /etc/openwrt_release ] || { echo "Run this on the OpenWrt router (ssh root@192.168.1.1)."; return 1; }
	. /etc/openwrt_release
	if command -v apk >/dev/null; then
		manager=with_apk
	else
		case "${DISTRIB_RELEASE:-}" in
			24.10*) manager=with_opkg ;;
			*) echo "Topologifi needs OpenWrt 24.10 or newer; this is ${DISTRIB_RELEASE:-unknown}."; return 1 ;;
		esac
	fi
	case "${DISTRIB_ARCH:-}" in
		aarch64_*|x86_64) ;;
		*) echo "Topologifi is for aarch64 (ARM64) and x86_64 routers only; this one is ${DISTRIB_ARCH:-unknown}."; return 1 ;;
	esac

	echo "Adding the package feed ..."
	"$manager" || { rm -f /tmp/topologifi-key.pem /tmp/topologifi-key.pub; return 1; }
	echo "Done: open LuCI, Status -> Topology (log in again if the entry is missing)."
	case "$0" in /tmp/get.sh) rm -f "$0" ;; esac
	return 0
}
{ main "$@"; exit $?; }
