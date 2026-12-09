#!/bin/sh
# Runs inside the OpenWrt test container (started by vm-test.sh): builds a LAN
# of network namespaces, installs the package and checks it through ubus and
# HTTP. LuCI stays up afterwards for a look in the browser.
# Throwaway login of the container (bound to 127.0.0.1): root / topologifi-test
set -eu
PASSWORD=topologifi-test
fail=0
check() { # description, command...
	what="$1"
	shift
	if "$@" >/dev/null 2>&1; then echo "ok   $what"; else echo "FAIL $what"; fail=1; fi
}

mkdir -p /var/lock /var/run/ubus /var/log
# the OpenWrt mirror fails now and then: try again, and say so if it still does
fetch() { apk update >/dev/null 2>&1 && apk add ip-full >/dev/null 2>&1; }
fetch || { sleep 5; fetch; } || { sleep 15; fetch; } || { echo "FAIL cannot download ip-full"; exit 1; }
printf '%s\n%s\n' "$PASSWORD" "$PASSWORD" | passwd root >/dev/null 2>&1
# no procd here: run LuCI's first boot scripts (they register the theme)
for f in /etc/uci-defaults/*luci*; do sh "$f" >/dev/null 2>&1 || true; done

ip link add br-lan type bridge
ip addr add 10.77.0.1/24 dev br-lan
ip link set br-lan up
host() { # port address
	ip netns add "h-$1"
	ip link add "$1" type veth peer name eth0 netns "h-$1"
	ip link set "$1" master br-lan
	ip link set "$1" up
	ip -n "h-$1" addr add "$2/24" dev eth0
	ip -n "h-$1" link set eth0 up
}
host lan1 10.77.0.11
host lan2 10.77.0.12
host lan3 10.77.0.13
# a second MAC behind lan3: looks like a switch
ip -n h-lan3 link add mv0 link eth0 type macvlan mode bridge
ip -n h-lan3 addr add 10.77.0.14/24 dev mv0
ip -n h-lan3 link set mv0 up
for n in lan1:eth0 lan2:eth0 lan3:eth0 lan3:mv0; do
	ip netns exec "h-${n%:*}" ping -c1 -W2 -I "${n#*:}" 10.77.0.1 >/dev/null
done
mac_of() { ip -n "h-$1" link show eth0 | awk '/ether/{print $2}'; }

cat > /etc/config/network <<EOF
config interface 'lan'
	option device 'br-lan'
	option proto 'static'
config interface 'wan'
	option device 'eth0'
	option proto 'dhcp'
EOF
cat > /etc/config/dhcp <<EOF
config dnsmasq
config host
	option name 'nas'
	option mac '$(mac_of lan1)'
	option ip '10.77.0.11'
config host
	option name '<img src=x onerror=alert(1)>'
	option mac '$(mac_of lan2)'
config host
	option name 'offline-phone'
	option mac '02:00:00:00:00:99'
	option ip '10.77.0.99'
EOF

ubusd >/var/log/ubusd.log 2>&1 &
sleep 1
# LuCI's templates ask procd for "system board"; stand in for it
cat > /tmp/system.uc <<'EOF'
import * as ubus from "ubus";
import * as uloop from "uloop";
uloop.init();
ubus.connect().publish("system", {
	board: { call: () => ({ hostname: "OpenWrt", model: "test container", release: { distribution: "OpenWrt", version: "25.12.6" } }) },
	info: { call: () => ({ localtime: time(), uptime: 100, load: [ 0, 0, 0 ], memory: { total: 1, free: 1 } }) }
});
uloop.run();
EOF
ucode /tmp/system.uc >/var/log/system.log 2>&1 &
sleep 1
/sbin/rpcd -s /var/run/ubus/ubus.sock >/var/log/rpcd.log 2>&1 &
sleep 1

grep -qx "${ARCH:-aarch64_cortex-a53}" /etc/apk/arch || echo "${ARCH:-aarch64_cortex-a53}" >> /etc/apk/arch
reload() { kill -HUP "$(pidof rpcd)"; sleep 2; }
render() { ubus call topologifi render "$1"; }

check "package installs" apk add --allow-untrusted /pkg.apk
reload
check "ubus object registered" sh -c 'ubus -v list topologifi | grep -q render'
render '{"show":"offline"}' > /tmp/out.json
check "online count is 4" sh -c '[ "$(jsonfilter -i /tmp/out.json -e @.online)" = 4 ]'
check "offline count is 1" sh -c '[ "$(jsonfilter -i /tmp/out.json -e @.offline)" = 1 ]'
jsonfilter -i /tmp/out.json -e @.svg > /tmp/out.svg
for id in router port-lan1 port-lan2 port-lan3 sw-lan3 offline; do
	check "node $id" grep -q "data-id=\"$id\"" /tmp/out.svg
done
check "uplink is eth0" grep -q 'WAN · eth0 · DHCP' /tmp/out.svg
check "static name shown" grep -q '>nas</text>' /tmp/out.svg
check "hostile name escaped" grep -q '&lt;img src=x' /tmp/out.svg
check "no live markup from names" sh -c '! grep -q "<img" /tmp/out.svg'
check "fold works" sh -c 'ubus call topologifi render "{\"fold\":\"router\"}" | grep -q "+3"'

uhttpd -f -h /www -p 0.0.0.0:80 -x /cgi-bin -u /ubus -U /var/run/ubus/ubus.sock >/var/log/uhttpd.log 2>&1 &
sleep 1
rpc() { # session object method arguments
	uclient-fetch -qO- --post-data="{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"call\",\"params\":[\"$1\",\"$2\",\"$3\",$4]}" http://127.0.0.1/ubus
}
session="$(rpc 00000000000000000000000000000000 session login "{\"username\":\"root\",\"password\":\"$PASSWORD\"}" | jsonfilter -e '@.result[1].ubus_rpc_session')"
rpc "$session" topologifi render '{"show":"signal","fold":""}' > /tmp/http.json
check "render over HTTP with a session" grep -q '"svg"' /tmp/http.json
rpc 00000000000000000000000000000000 topologifi render '{}' > /tmp/anon.json
check "render refused without login" sh -c '! grep -q "\"svg\"" /tmp/anon.json'
rpc "$session" topologifi known '{"macs":"020000000009"}' > /tmp/known.json
check "a confirmed device is stored" grep -qi "02:00:00:00:00:09" /etc/config/topologifi
rpc 00000000000000000000000000000000 topologifi known '{"macs":"02000000000a"}' >/dev/null 2>&1
rpc "$session" topologifi known '{"macs":"nonsense"}' >/dev/null 2>&1
check "no confirming without login or with nonsense" sh -c '[ "$(grep -c "option mac" /etc/config/topologifi)" = 1 ]'

check "package removes" apk del luci-app-topologifi
reload
check "no files left" sh -c '! ls /usr/libexec/rpcd/topologifi /www/luci-static/resources/view/topologifi.js /usr/share/luci/menu.d/luci-app-topologifi.json /usr/share/rpcd/acl.d/luci-app-topologifi.json 2>/dev/null | grep -q .'
check "ubus object gone" sh -c '! ubus list | grep -qx topologifi'
check "package installs again" apk add --allow-untrusted /pkg.apk
reload

[ "$fail" = 0 ] && echo "DONE PASS" || echo "DONE FAIL"
exit "$fail"
