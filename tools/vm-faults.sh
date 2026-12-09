#!/bin/sh
# A second end-to-end test: an OpenWrt container that really boots (procd,
# netifd, firewall) with a fake LAN and WAN made of network namespaces. Pulls a
# "cable", restarts the network, reboots, and exercises traffic, renaming, the
# vendor database and LLDP.
# usage: sh tools/vm-faults.sh      (after tools/package.sh)
# Leaves LuCI on http://127.0.0.1:8099 ; remove with: docker rm -f topologifi-vm
set -eu
cd "$(dirname "$0")/.."
apk="$(ls -t dist/luci-app-topologifi-*.apk | grep -v _x86_64 | head -n1)"
vm() { docker exec topologifi-vm sh -c "$1"; }
fail=0
check() { # description, command run in the container
	if vm "$2" >/dev/null 2>&1; then echo "ok   $1"; else echo "FAIL $1"; fail=1; fi
}
wait_for() { # command; up to 60 s
	i=0
	until vm "$1" >/dev/null 2>&1; do
		i=$((i + 1))
		[ "$i" -lt 60 ] || return 1
		sleep 1
	done
}

docker rm -f topologifi-vm >/dev/null 2>&1 || true
docker run -d --name topologifi-vm --privileged --platform linux/aarch64_generic -p 127.0.0.1:8099:80 \
	openwrt/rootfs:armsr-armv8-25.12.6 sleep 86400 >/dev/null
echo "step: packages"
vm 'mkdir -p /var/lock /var/run; apk update >/dev/null 2>&1 && apk add ip-full arp-scan-database lldpd >/dev/null 2>&1'
docker cp "$apk" topologifi-vm:/root/pkg.apk
vm 'printf "topologifi-test\ntopologifi-test\n" | passwd root >/dev/null 2>&1'

# the "hardware": three LAN sockets with a host each, and the provider on wan0
docker exec -i topologifi-vm sh -c 'cat > /root/hardware.sh' <<'EOT'
host() { # namespace port address [mac]
	ip netns del "$1" 2>/dev/null; rm -f "/var/run/netns/$1"
	ip link del "$2" 2>/dev/null
	ip netns add "$1"
	ip link add "$2" type veth peer name eth0 netns "$1"
	[ -z "$4" ] || ip -n "$1" link set eth0 address "$4"
	ip -n "$1" addr add "$3/24" dev eth0
	ip -n "$1" link set eth0 up
	ip link set "$2" up
}
host h1 lan1 10.77.0.11 02:00:00:00:01:01
host h2 lan2 10.77.0.12 02:00:00:00:01:02
host h3 lan3 10.77.0.13 24:6f:28:00:00:09
host inet wan0 198.51.100.1
for n in h1 h2 h3; do ip -n "$n" route add default via 10.77.0.1; done
ip -n inet route add 10.77.0.0/24 via 198.51.100.2
EOT
docker exec -i topologifi-vm sh -c 'cat > /etc/init.d/hardware; chmod +x /etc/init.d/hardware; /etc/init.d/hardware enable' <<'EOT'
#!/bin/sh /etc/rc.common
START=15
start() {
	ip route del default 2>/dev/null
	sh /root/hardware.sh
}
EOT
docker exec -i topologifi-vm sh -c 'cat > /etc/config/network' <<'EOT'
config interface 'loopback'
	option device 'lo'
	option proto 'static'
	option ipaddr '127.0.0.1'
	option netmask '255.0.0.0'
config device
	option name 'br-lan'
	option type 'bridge'
	list ports 'lan1'
	list ports 'lan2'
	list ports 'lan3'
config interface 'lan'
	option device 'br-lan'
	option proto 'static'
	option ipaddr '10.77.0.1'
	option netmask '255.255.255.0'
config interface 'wan'
	option device 'wan0'
	option proto 'static'
	option ipaddr '198.51.100.2'
	option netmask '255.255.255.0'
	option gateway '198.51.100.1'
EOT
docker exec -i topologifi-vm sh -c 'cat > /etc/config/firewall' <<'EOT'
config defaults
	option input 'ACCEPT'
	option output 'ACCEPT'
	option forward 'ACCEPT'
EOT
docker exec -i topologifi-vm sh -c 'cat > /etc/config/dhcp' <<'EOT'
config dnsmasq
config host
	option name 'nas'
	option mac '02:00:00:00:01:01'
	option ip '10.77.0.11'
config host
	option name 'work-pc'
	option mac '02:00:00:00:01:02'
EOT
docker exec -i topologifi-vm sh -c 'cat > /etc/config/lldpd' <<'EOT'
config lldpd 'config'
	list interface 'lan1'
	list interface 'lan2'
	list interface 'lan3'
EOT

echo "step: boot"
# the container's own init: restart with /sbin/init as the first process
docker commit -c 'CMD ["/sbin/init"]' topologifi-vm topologifi-vm-image >/dev/null
docker rm -f topologifi-vm >/dev/null
docker run -d --name topologifi-vm --privileged --platform linux/aarch64_generic -p 127.0.0.1:8099:80 topologifi-vm-image >/dev/null
wait_for 'ubus list network.interface.lan' || { echo "FAIL boot"; echo "DONE FAIL"; exit 1; }
check "package installs on a running system" 'echo aarch64_cortex-a53 >> /etc/apk/arch; apk add --allow-untrusted /root/pkg.apk'
wait_for 'ubus -v list topologifi | grep -q render' || echo "FAIL ubus object after install"

traffic='for h in h1 h2 h3; do ip netns exec $h ping -c1 -W2 10.77.0.1 >/dev/null; done'
svg() { echo "ubus call topologifi render '{\"show\":\"$1\"}' | jsonfilter -e @.svg"; }
settled() { # label
	vm "$traffic" >/dev/null 2>&1 || true
	for id in router port-lan1 port-lan2 port-lan3; do
		check "$1: node $id" "$(svg '') | grep -q 'data-id=\"$id\"'"
	done
	check "$1: three devices online" '[ "$(ubus call topologifi render | jsonfilter -e @.online)" = 3 ]'
	check "$1: uplink is wan0" "$(svg '') | grep -q 'WAN · wan0 · static'"
}
sleep 3
settled "boot"

echo "step: cable"
vm 'ip -n h1 link set eth0 down'
sleep 2
check "pulled cable: lan1 has nothing behind it" "! $(svg '') | grep -q 'data-id=\"port-lan1\"'"
vm 'ip -n h1 link set eth0 up'
# the host lost its default route with the link
vm 'ip -n h1 route replace default via 10.77.0.1'
sleep 3
vm "$traffic" >/dev/null 2>&1 || true
check "plugged back: lan1 returns" "$(svg '') | grep -q 'data-id=\"port-lan1\"'"

echo "step: network restart"
vm '/etc/init.d/network restart'
sleep 8
settled "network restart"

echo "step: rename, vendor, traffic, infrastructure, LLDP"
check "vendor names an unnamed device" "$(svg '') | grep -q '>Espressif</text>'"
check "rename over ubus" 'ubus call topologifi alias "{\"mac\":\"020000000102\",\"name\":\"Desk\",\"icon\":\"laptop\"}" | grep -q saved'
check "new name and picture shown" "$(svg '') | grep -q '>Desk</text>' && $(svg '') | grep -q 'tpi-laptop'"
vm "$(svg traffic) >/dev/null" || true
vm 'ip netns exec h1 ping -q -c 4 -s 30000 198.51.100.1 >/dev/null' || true
check "uplink traffic is measured" "$(svg traffic) | grep -qE 'tp-link[^<]*>↓ [0-9.]+ (k|M)bit/s'"
# veth ports are not sockets: the panel itself is covered by the unit tests
check "no port panel without hardware ports" '[ -z "$(ubus call topologifi render "{\"show\":\"infra\"}" | jsonfilter -e @.panel)" ]'
check "infrastructure view hides devices" "! $(svg infra) | grep -q 'data-id=\"c-'"
# lldpd does not always pick the ports up again after the network restart
vm '/etc/init.d/lldpd restart' >/dev/null 2>&1 || true
sleep 3
# its own interface and no config file: the router's one names the router's ports
vm 'ip netns exec h2 lldpd -O /dev/null -I eth0 -u /tmp/lldp-h2.sock -S "Managed switch" >/dev/null 2>&1' || echo "note: second lldpd did not start"
sleep 2
vm 'ip netns exec h2 lldpcli -u /tmp/lldp-h2.sock update' >/dev/null 2>&1 || true
if wait_for 'lldpctl -f keyvalue | grep -q "lldp.lan2.chassis"'; then
	check "LLDP neighbour is drawn" "$(svg '') | grep -q 'announced by LLDP'"
else
	echo "FAIL LLDP neighbour not seen by lldpd"
	fail=1
fi

echo "step: reboot"
docker restart topologifi-vm >/dev/null
wait_for 'ubus -v list topologifi | grep -q render' || { echo "FAIL ubus object after reboot"; fail=1; }
sleep 8
settled "reboot"
check "reboot: the new name survived" "$(svg '') | grep -q '>Desk</text>'"
check "reboot: LuCI answers" 'uclient-fetch -qO- http://127.0.0.1/cgi-bin/luci/ 2>&1 | grep -qi luci || [ -n "$(pidof uhttpd)" ]'

[ "$fail" = 0 ] && echo "DONE PASS" || echo "DONE FAIL"
exit "$fail"
