#!/bin/sh
# rpcd re-reads its plugins and ACLs; LuCI rebuilds the menu.
rm -f /tmp/luci-indexcache*
rm -rf /tmp/luci-modulecache
/etc/init.d/rpcd reload >/dev/null 2>&1
# Collectors, if any are configured; the service starts nothing otherwise.
[ -x /etc/init.d/topologifi ] && { /etc/init.d/topologifi enable; /etc/init.d/topologifi restart; } >/dev/null 2>&1
exit 0
