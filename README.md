![Topologifi: a live network map for OpenWrt](docs/brand/topologifi-readme-hero.png)

**A live network map for OpenWrt: internet → router → ports and Wi-Fi → every device, with internet traffic moving
along the lines. A LuCI page for ARM64 (aarch64) and x86_64 routers.**

[Русская версия](README.ru.md)

[✨ Features](#-features) · [📸 Screenshots](#-screenshots) · [✅ Requirements](#-requirements) ·
[🚀 Install](#install) · [🔄 Update](#update) · [🗑️ Uninstall](#uninstall) · [🖱️ Using it](#️-using-it) ·
[🔒 Privacy](#-privacy-and-security) · [🔧 How it works](#-how-it-works)

## ✨ Features

🆕 marks what is new since 1.0.

**🗺️ The map**

- Internet, router, LAN ports and Wi-Fi bands, and what hangs on each, drawn left to right, or 🆕 top to bottom for a wide screen
- Drag, zoom, fold any branch, 🆕 full screen
- Live internet traffic: moving lines and rates per device, port and uplink
- Infrastructure view: ports and radios with device counts, a port panel, link up/down history
- Tailscale and WireGuard peers, Docker containers; 🆕 a VPN that carries all your traffic shows it

**🔎 Finding and noticing**

- 🆕 Search by name, IP or MAC; the map moves to the device
- 🆕 New devices are marked until you say they are yours
- 🆕 Weak Wi-Fi is flagged (worse than −70 dBm)
- 🆕 A gigabit device linked at 100 Mbit/s or less is flagged: check the cable
- 🆕 A configured backup WAN stands left of the router beside the main one; a dashed line marks the idle one, and "default route" says which one carries the traffic
- 🆕 Save the map as PNG or SVG, without MAC addresses
- 🆕 Moving dashes stand still when your system asks for less motion; an Animated / Paused toggle in the panel (shown only then) lets them move anyway
- 🆕 Redesigned panel and toolbar: segmented controls, grouped filters, one-click "Clear filters", icon buttons with tooltips and light/dark colours that follow your theme
- 🆕 Redrawn icons for ports, switches, the internet, Wi-Fi, VPN and containers, in the style of the device pictures
- 🆕 Over 30 pictures to pick for a device (and guessed from its name) in an alphabetical list: TV box, light bulb, thermostat, robot vacuum, smart-home hub, access point, home appliance, refrigerator, smart lock, sensor, single-board computer, modern and classic desk phones, outdoor and indoor cameras, e-reader, printer and more
- 🆕 VPN peers and containers can be renamed and given a picture too (click the node); a horizontal list of many devices is now connected to its line in every column
- 🆕 More than one access point? Give any device — or an inferred "Switch" behind a wired port — the "Access point" picture (and your own name), then open any other device and pick "Connected to" to put it under that access point (saved across reboots, with traffic summed on the AP; the router cannot tell which one a Wi-Fi client uses)

**🖼️ Your devices**

- Pictures picked from the host name; rename a device, change its picture or use your own photo
- Labels and filters: signal, SSID, channel, Wi-Fi rate, wired speed, offline devices, unused ports

**🪶 On the router**

- No daemon, zero idle CPU/RAM: runs only while the page is open, with nothing kept in memory after you close the tab
- A 0.8 MB static Rust binary (no extra dependencies), one picture in about 40 ms on a GL-MT6000
- 🆕 OpenWrt 24.10 as well as 25.12 and newer
- Light and dark, following the LuCI theme

## 📸 Screenshots

The pictures show an invented network.

**The map**: traffic, a new device, a weak signal, a backup WAN without a cable.

![Topology view in LuCI](docs/screenshots/topology.png)

**Search and a new device**: the found device is framed, its details offer "This is mine".

![Search and device details](docs/screenshots/search.png)

**Infrastructure** (light theme): ports, link history, a slow cable.

![Infrastructure view in LuCI](docs/screenshots/infrastructure.png)

<details>
<summary><b>The whole map at once</b></summary>

![The map of an invented home network: traffic flows from the internet through the router to the busy devices](docs/topology.svg)

</details>

## ✅ Requirements

- OpenWrt **24.10** (`opkg`) or **25.12 and newer** (`apk`), with LuCI.
- An **ARM64 (aarch64)** or **x86_64** router (🆕 x86_64 is tested in an emulator only: reports from real hardware are welcome).
- Tested on a GL.iNet GL-MT6000 (Flint 2). Reports from other routers are welcome.

## 🚀 Install, update, uninstall

All commands run **on the router** (`ssh root@192.168.1.1`).

### Install

```sh
wget -qO /tmp/get.sh https://raw.githubusercontent.com/d1-m4ss/topologifi/main/get.sh && sh /tmp/get.sh
```

It adds the project's signed package feed to the router (once) and installs `luci-app-topologifi`.
Then open **Status → Topology** (log in again if the entry is missing).

<details>
<summary><b>The same by hand</b></summary>

OpenWrt 25.12 and newer:

```sh
wget -O /etc/apk/keys/topologifi.pem https://d1-m4ss.github.io/topologifi/topologifi.pem
```

```sh
. /etc/openwrt_release; echo "https://d1-m4ss.github.io/topologifi/apk/$DISTRIB_ARCH/packages.adb" >> /etc/apk/repositories.d/customfeeds.list
```

```sh
apk update && apk add luci-app-topologifi
```

OpenWrt 24.10:

```sh
wget -O /tmp/topologifi.pub https://d1-m4ss.github.io/topologifi/topologifi-opkg.pub && cp /tmp/topologifi.pub /etc/opkg/keys/$(usign -F -p /tmp/topologifi.pub)
```

```sh
. /etc/openwrt_release; echo "src/gz topologifi https://d1-m4ss.github.io/topologifi/opkg/$DISTRIB_ARCH" >> /etc/opkg/customfeeds.conf
```

```sh
opkg update && opkg install luci-app-topologifi
```

</details>

### Update

OpenWrt 25.12 and newer:

```sh
apk update && apk upgrade luci-app-topologifi
```

OpenWrt 24.10:

```sh
opkg update && opkg upgrade luci-app-topologifi
```

Or **System → Software** in LuCI. Your device names and pictures are kept.

### Uninstall

OpenWrt 25.12 and newer:

```sh
apk del luci-app-topologifi
```

OpenWrt 24.10:

```sh
opkg remove luci-app-topologifi
```

The names you gave to devices stay in `/etc/config/topologifi`. To forget the feed as well, delete
`/etc/apk/keys/topologifi.pem` and the `topologifi` line in `/etc/apk/repositories.d/customfeeds.list`
(24.10: the `topologifi` line in `/etc/opkg/customfeeds.conf`).

**After a firmware upgrade** the package is gone, as any package you added yourself: run
`apk update && apk add luci-app-topologifi` (24.10: `opkg update && opkg install luci-app-topologifi`) again.
The feed, its key, device names and your pictures are kept.
Attended Sysupgrade (`owut`) builds images from official packages only, so leave this one out of the request.

## 🖱️ Using it

- **Drag** to move, **wheel or pinch** to zoom, click the blue dot to **fold** a branch.
- Click a device, VPN peer, container or inferred wired switch for its details; there you can **rename** it, change its **picture**, or pick **Connected to** to place it under an access point (**Enter** saves, **Esc** closes).
- Tick **Show internet traffic** to see who is online right now.
- **Find** takes a name, an IP or a MAC address; Enter goes to the next match.
- **Download** saves the whole map as PNG or SVG.
- **Full screen** (the last button) gives the map the whole screen; **Esc** or the same button brings the page back.
- **Left to right / Top to bottom** (above the filters) chooses the direction the map grows; downwards suits a screen that is wide but not tall.
- A **new** badge marks a device with no static lease that you have neither renamed nor confirmed. Press
  **This is mine** in its details, or **All mine** to accept everything at once.

### Optional extras

On OpenWrt 24.10 use `opkg install` instead of `apk add`.

| For | You need |
|---|---|
| vendor names for unnamed devices | `apk add arp-scan-database` (1.4 MB) |
| real names of managed switches and access points | `apk add lldpd` (a background daemon) |
| traffic per device | connection tracking accounting, on by default in OpenWrt |
| your provider's name instead of "Internet" | tick **Provider name** (see [privacy](#-privacy-and-security)) |

### Your own pictures

Put a file (png, webp, jpg or svg) into `/www/luci-static/resources/topologifi/devices/` on the router:

- `<name>.png`: the name shown under the picture (your own one if you renamed the device) in lower case, anything
  else turned into `-` (`John's iPhone` → `john-s-iphone.png`);
- `<mac>.png`: twelve lower-case hex digits, for one particular device;
- `router.png`, `internet.png`: the router and the provider.

### Reading the map

| You see | It means |
|---|---|
| Switch, N devices | several MAC addresses behind one socket: a switch, access point or hypervisor (click to rename it or change its picture) |
| Unknown port | the device answers, but the bridge no longer remembers its port |
| Offline | known from static leases or DHCP, not seen now |
| weak signal | the Wi-Fi signal is worse than −70 dBm |
| device can do 1 GbE | the device offers more than the 100 or 10 Mbit/s it got: check the cable |
| dashed line, standby / not connected | a configured provider the default route does not go through now, with or without a link |
| default route | with several providers: the one the default route leaves through now |
| a port with no devices | the link is up, nothing has sent anything recently (a sleeping PC) |
| +N after an address | the device has N more IPv4 addresses (hover to see them) |

Devices sharing one static name (phones with random MAC addresses) are drawn once.

### Access points, switches and Proxmox hosts

topologifi can draw what hangs behind other OpenWrt access points (Wi-Fi clients
under their AP), switch ports and the machine that runs each container or VM.
One helper on the router prepares an AP, and background *collectors* configured in
`/etc/config/topologifi_collect` feed in switches and hypervisors. See
[docs/SETUP.md](docs/SETUP.md) and [docs/topologifi.8.md](docs/topologifi.8.md).

## 🔒 Privacy and security

- Nothing leaves the router, with one exception you have to tick: **Provider name** asks Team Cymru (and Cloudflare if the router has no public IPv4)
  over DNS which network your public address belongs to, normally once a day (and again after a reboot or a failed
  try).
- A saved picture of the map has no MAC addresses, but it does show names and IP addresses.
- The page needs your LuCI login. Device names from the network are treated as untrusted text.
- It reads netlink, sysfs, `/tmp/dhcp.leases` and `/etc/config`. It writes to flash only `/etc/config/topologifi`
  (when you rename or confirm a device) and `/etc/topologifi.provider` (when the provider name changes).

## 🔧 How it works

A small Rust program (an rpcd plugin) reads the state of the router, builds the tree and draws it as SVG. The page in
the browser only shows, moves and zooms that picture, and asks for a fresh one every 5 seconds while its tab is
visible. Close the tab and nothing is left running.

## 🛠️ For maintainers

Docker is all that is needed; the other architecture is built under emulation.

```sh
sh tools/package.sh      # dist/luci-app-topologifi-<version>.apk and .ipk
sh tools/vm-test.sh      # end-to-end test in an OpenWrt container
sh tools/vm-faults.sh    # booting container: cable, network restart, reboot
sh tools/vm-feed.sh      # apk feed: install, update, remove, foreign signature
sh tools/vm-opkg.sh      # the same for the opkg feed on OpenWrt 24.10

# x86_64 (vm-test, vm-feed and vm-opkg take the word; build its package with X86_64=1 first)
X86_64=1 sh tools/package.sh && sh tools/vm-test.sh x86_64
```

Unit tests: `cargo test`. Screenshots use the invented network of `examples/demo.rs`.

**Releasing.** Set the version in `Cargo.toml`, commit, push a tag `v<version>`. CI tests, builds, creates the
GitHub release and publishes the signed feeds to GitHub Pages. It needs, once: the secret `APK_SIGN_KEY` (an ECDSA
P-256 private key, `openssl ecparam -name prime256v1 -genkey -noout`; keep a copy, routers trust its public half);
for the opkg feed the secret `USIGN_KEY` (`usign -G`) with its public half in `keys/topologifi-opkg.pub`;
Pages with source "GitHub Actions"; and tags `v*` allowed to deploy to the `github-pages` environment.

## 💡 Inspiration

The idea comes from the topology view of UniFi OS. Topologifi is written from scratch and is not affiliated with or
endorsed by Ubiquiti; UniFi is a trademark of Ubiquiti Inc.

## 📄 License

[Apache-2.0](LICENSE). © 2026 d1-m4ss. Icons: [Lucide](https://lucide.dev), ISC (see
[NOTICE](NOTICE)).
