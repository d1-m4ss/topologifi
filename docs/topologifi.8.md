# topologifi(8)

## NAME
topologifi — rpcd plugin and background collector service of luci-app-topologifi

## SYNOPSIS
`/usr/libexec/rpcd/topologifi list`
`/usr/libexec/rpcd/topologifi call render|alias|known` (JSON on standard input; used by rpcd)
`/usr/libexec/rpcd/topologifi daemon`
`/usr/libexec/rpcd/topologifi collect`
`/usr/libexec/rpcd/topologifi links`

## DESCRIPTION
`list` and `call` are the rpcd plugin interface used by the LuCI page.
`daemon` is run by `/etc/init.d/topologifi`; it runs the collectors of
`/etc/config/topologifi_collect` when their interval is up and re-reads the file
every five seconds. `collect` runs each enabled collector once and prints `name: ok`
or `name: failed` (exit status 1 if any failed). `links` prints what the router reports
about its sockets, for a bug report.

## FILES
- `/etc/config/topologifi` — names, pictures and access-point parents given to devices (rewritten whole by the page; do not put other sections in it).
- `/etc/config/topologifi_collect` — collectors, see below.
- `/tmp/topologifi.d/<name>.<feed>` — last good answer of a collector.
- `/etc/topologifi.remotes`, `/tmp/topologifi.remotes`, `/tmp/topologifi.nests` — static or externally written feeds, read in addition.
- `/usr/libexec/topologifi/collectors/` — shipped collectors; `/usr/libexec/topologifi/provision-ap` — AP helper.
- `/root/.ssh/topologifi_ed25519` — key used to reach APs and Proxmox hosts.

## COLLECTOR OPTIONS (`config collector '<name>'`)
| option | default | meaning |
|---|---|---|
| `command` | – | shell command; prints the JSON feed on stdout, exit 0 |
| `feed` | `remotes` | `remotes` or `nests` |
| `interval` | 60 | seconds between runs, at least 5 |
| `timeout` | 30 | seconds before the command is killed |
| `enabled` | 1 | `0`, `false`, `no`, `off` disable it |

## SEE ALSO
docs/SETUP.md
