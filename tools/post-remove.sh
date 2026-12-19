#!/bin/sh
# What the page remembered goes with it; the names given to devices stay.
# opkg also runs this on an upgrade, where nothing is to be forgotten.
[ "${1:-}" = upgrade ] && exit 0
[ -x /etc/init.d/topologifi ] && { /etc/init.d/topologifi stop; /etc/init.d/topologifi disable; } >/dev/null 2>&1
rm -rf /etc/topologifi.provider /tmp/topologifi.* /tmp/topologifi.d
rm -f /tmp/luci-indexcache*
rm -rf /tmp/luci-modulecache
/etc/init.d/rpcd reload >/dev/null 2>&1
exit 0
