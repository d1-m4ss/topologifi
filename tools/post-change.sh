#!/bin/sh
# rpcd re-reads its plugins and ACLs; LuCI rebuilds the menu.
rm -f /tmp/luci-indexcache*
rm -rf /tmp/luci-modulecache
/etc/init.d/rpcd reload >/dev/null 2>&1
exit 0
