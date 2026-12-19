# Setting up topologifi with several devices

topologifi draws the network of the router it is installed on. With the pieces
below it also draws what hangs behind other access points and switches, and
which machine runs which container or VM.

```
router (topologifi installed)
 ├─ switch ── ports ── devices          ← switch plugin (optional)
 ├─ OpenWrt access point ── Wi-Fi ── clients   ← provisioned once, from the router
 └─ Proxmox host ── containers, VMs     ← nests plugin (optional)
```

![A switch with ports and a second access point behind the router](screenshots/multi-topology.png)

(The demo network: `cargo run --example demo -- signal multi`.)

Everything runs **on the router**. Nothing is needed on the access points beyond
one command run from the router, and nothing at all on machines that are not
polled; they still show up from DHCP, ARP and LLDP.

## 1. The router

Install the package (see the README), then check:

```sh
ubus call topologifi render '{}' | head -c 200      # prints an SVG
```

Access points and switches are found by name in the DHCP leases, `/etc/hosts`
and the extra host files dnsmasq reads (`option addnhosts` in `/etc/config/dhcp`):
a name that starts with `wifi-`, `wifi_`, `ap-`, `ap_`, or contains
`access-point` or `unifi` is an access point; `switch`, `sw-`, `tl-sg…` a switch.
Name your devices that way and they are picked up without further setup.

## 2. OpenWrt access points ("slaves")

The router reads each AP's Wi-Fi clients over the AP's `ubus` HTTP endpoint
(`/ubus`, served by `uhttpd-mod-ubus`, present in a default OpenWrt image), or over
SSH as a fallback. It needs two things on the AP, and one helper puts them there.
Run it **on the router**, once per AP, while root SSH to the AP still works:

```sh
/usr/libexec/topologifi/provision-ap 192.168.1.2
```

It
- authorises the router's `topologifi` key on the AP (creates it if missing), and
- allows *unauthenticated, read-only* ubus calls for five harmless objects:
  `hostapd.*:get_clients`, `iwinfo:devices|info`, `system:board`,
  `network.device:status`. None of them exposes a key or a passphrase.

Run it again to repair, and `provision-ap <ip> --remove` to undo the ACL.
If you would rather not open ubus, skip the ACL part: the SSH key alone is enough
(slower, and only 8 s of cache). An AP is shown without radios until one of the two works.

APs with their own switch chip (many Atheros and MikroTik boards) also show
their wired `ether1…N` ports via `swconfig`, read over SSH.

## 3. Collectors (background jobs on the router)

A *collector* is a small program that prints a JSON feed. The `topologifi`
service runs the ones you configure on a timer and stores the last good answer.

`/etc/config/topologifi_collect`:

```
config collector 'office-switch'
	option command '/usr/libexec/topologifi/collectors/tplink-switch --address 192.168.1.3 --name switch-office --mac aa:bb:cc:00:00:01 --uplink-device router --uplink-port lan1'
	option feed 'remotes'          # 'remotes' (devices with ports) or 'nests'
	option interval '60'           # seconds, minimum 5
	option timeout '30'            # seconds before the job is killed
	option enabled '1'

config collector 'hypervisors'
	option command '/usr/libexec/topologifi/collectors/pve-nests 192.168.1.20 192.168.1.21'
	option feed 'nests'
	option interval '300'
```

```sh
/etc/init.d/topologifi enable && /etc/init.d/topologifi restart   # after editing
topologifi collect        # = /usr/libexec/rpcd/topologifi collect: run every job once, say ok/failed
ls /tmp/topologifi.d      # the stored answers
```

The service starts no process while no collector is configured. Answers that
do not parse, or lack the expected list, are thrown away and the previous one stays,
until it is ten intervals old. Stop a collector by setting `option enabled '0'`.

### Feed formats

`remotes`: `{"devices":[{"name":"switch-office","kind":"switch","address":"192.168.1.3","mac":"aa:bb:cc:00:00:01","model":"…","uplink":{"device":"router","port":"lan1"},"ports":[{"name":"1","up":true,"speed_mbps":1000,"macs":["aa:bb:cc:00:00:10"]}]}]}`
(`uplink.device` may be empty or omitted for a local router port; `kind` is `switch` or `accesspoint`.)

`nests`: `{"nests":[{"parent":"192.168.1.20","child":"192.168.1.62","kind":"lxc"}]}`
(the child is drawn inside the parent machine instead of as a separate box).

Write your own collector in any language the router has (a shell script is
enough): print the feed to standard output and exit 0.

### Plugins that ship with the package

| plugin | what it reads | needs |
|---|---|---|
| `tplink-switch` | ports and MAC table of a TP-Link JetStream switch (CLI over SSH) | `openssh-client` on the router (the dropbear client cannot speak the switch's old key exchange); the router's switch key authorised on the switch |
| `pve-nests` | running containers and VMs of Proxmox hosts, matched to IPs through the router's neighbour table | the router's `topologifi` key authorised for `root` on each Proxmox host (read-only commands only: `pct list/config`, `qm list/config`; a `command=`-restricted key is possible) |

Options of `tplink-switch`: `--address --name --model --mac --uplink-device
--uplink-port --label PORT=TEXT (repeatable) --skip PORT (repeatable) --user --key`.
Try one by hand before putting it in the config; it prints the feed or the reason.

Other switch makes: not built in. Anything with SNMP, a CLI or a web page can
be a collector; the feed format above is the whole contract.

## 4. Troubleshooting

- *An AP shows no radios:* run `provision-ap` again; then
  `curl -s http://<ap>/ubus -d '{"jsonrpc":"2.0","id":1,"method":"call","params":["00000000000000000000000000000000","system","board",{}]}'`
  must answer with the board name.
- *A collector never shows up:* `topologifi collect`; `logread -e topologifi`;
  run the command from the config by hand.
- *Nests are empty:* the router has not seen the guest's MAC yet (`ip neigh`), or the
  key is not authorised on the Proxmox host.
- After `apk upgrade luci-app-topologifi` the packaged binary replaces any custom one.
