#!/bin/sh
# Builds the packages for both package managers and, given a key, the signed apk
# index. Runs inside an Alpine container (apk-tools 3) as root, so that the files
# in the packages belong to root:
#   docker run --rm -v "$PWD:/src:ro" -v "$PWD/dist:/out" alpine:3.25 \
#     sh /src/tools/build-feed.sh /out/topologifi /out/feed [/path/to/key.pem]
# The first argument is the aarch64 binary. With X86_64_BINARY=<path> the x86_64
# package is built as well.
# Output: <out>/apk/<arch>/luci-app-topologifi-<version>.apk (OpenWrt 25.12+),
# with a key also <out>/apk/<arch>/packages.adb and <out>/topologifi.pem;
# <out>/opkg/<arch>/ with the ipk and its Packages index (OpenWrt 24.10), which
# tools/sign-opkg.sh signs. The public half of that key is
# keys/topologifi-opkg.pub, or the file named by OPKG_PUB.
# PKG_RELEASE=<n> sets the package release number, 1 by default.
set -eu
binary=${1:?binary} out=${2:?output directory} key=${3:-}
src=$(cd "$(dirname "$0")/.." && pwd)
# The same binary serves every aarch64 core; x86_64 has one name.
families=aarch64
[ -z "${X86_64_BINARY:-}" ] || families="$families x86_64"
arches_of() {
	case $1 in
		aarch64) echo 'aarch64_cortex-a53 aarch64_cortex-a72 aarch64_cortex-a76 aarch64_generic' ;;
		x86_64) echo x86_64 ;;
	esac
}
binary_of() {
	case $1 in
		aarch64) echo "$binary" ;;
		x86_64) echo "$X86_64_BINARY" ;;
	esac
}
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$src/Cargo.toml" | head -n1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
version=$version-r${PKG_RELEASE:-1}
pub=${OPKG_PUB:-$src/keys/topologifi-opkg.pub}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# The files of the package, for the binary of one family, in $work/<family>/root.
stage() {
	root=$work/$1/root
	mkdir -p "$root/www/luci-static/resources/topologifi/devices" "$root/usr/libexec/rpcd" "$root/usr/libexec/topologifi/collectors" "$root/usr/share/licenses/luci-app-topologifi"
	cp -r "$src/root/." "$root/"
	cp -r "$src/htdocs/." "$root/www/"
	cp "$src/LICENSE" "$src/NOTICE" "$root/usr/share/licenses/luci-app-topologifi/"
	cp "$2" "$root/usr/libexec/rpcd/topologifi"
	find "$root" \( -name .DS_Store -o -name '._*' \) -delete
	find "$root" -type d -exec chmod 755 {} +
	find "$root" -type f -exec chmod 644 {} +
	chmod 755 "$root/usr/libexec/rpcd/topologifi"
	chmod 755 "$root/etc/init.d/topologifi" "$root/usr/libexec/topologifi/provision-ap" "$root"/usr/libexec/topologifi/collectors/*
	chown -R 0:0 "$root"
}

# OpenWrt 24.10. Its sysupgrade must keep the feed's key; opkg names the key file
# after the key number inside it.
number=
if [ -f "$pub" ]; then
	number=$(sed -n 2p "$pub" | base64 -d | head -c 10 | tail -c 8 | od -An -tx1 | tr -d ' \n')
	mkdir -p "$out"
	cp "$pub" "$out/topologifi-opkg.pub"
fi
echo 2.0 >"$work/debian-binary"

for family in $families; do
	stage "$family" "$(binary_of "$family")"
	root=$work/$family/root
	for arch in $(arches_of "$family"); do
		dir=$out/apk/$arch
		rm -rf "$dir"
		mkdir -p "$dir"
		apk mkpkg \
			--info name:luci-app-topologifi \
			--info "version:$version" \
			--info "arch:$arch" \
			--info license:Apache-2.0 \
			--info maintainer:d1-m4ss \
			--info url:https://github.com/d1-m4ss/topologifi \
			--info "description:Network topology page for LuCI" \
			--info "depends:luci-base rpcd" \
			--script "post-install:$src/tools/post-change.sh" \
			--script "post-upgrade:$src/tools/post-change.sh" \
			--script "post-deinstall:$src/tools/post-remove.sh" \
			--files "$root" \
			--output "$dir/luci-app-topologifi-$version.apk"
		[ -z "$key" ] || (cd "$dir" && apk mkndx --allow-untrusted --sign-key "$key" --output packages.adb ./*.apk)
	done

	cp -a "$root" "$work/$family/ipk-root"
	[ -z "$number" ] || printf '/etc/opkg/keys/%s\n' "$number" >>"$work/$family/ipk-root/lib/upgrade/keep.d/luci-app-topologifi"
	size=$(find "$work/$family/ipk-root" -type f -exec cat {} + | wc -c | tr -d ' ')
	tar -C "$work/$family/ipk-root" -czf "$work/$family/data.tar.gz" .
	for arch in $(arches_of "$family"); do
		dir=$out/opkg/$arch
		rm -rf "$dir"
		mkdir -p "$dir" "$work/$family/control"
		cp "$src/tools/post-change.sh" "$work/$family/control/postinst"
		cp "$src/tools/post-remove.sh" "$work/$family/control/postrm"
		chmod 755 "$work/$family/control/postinst" "$work/$family/control/postrm"
		cat >"$work/$family/control/control" <<-CONTROL
		Package: luci-app-topologifi
		Version: $version
		Depends: libc, luci-base, rpcd
		Section: luci
		Architecture: $arch
		Maintainer: d1-m4ss
		License: Apache-2.0
		Installed-Size: $size
		Description: Network topology page for LuCI
		CONTROL
		tar -C "$work/$family/control" -czf "$work/$family/control.tar.gz" .
		file=luci-app-topologifi_${version}_$arch.ipk
		cp "$work/debian-binary" "$work/$family/debian-binary"
		tar -C "$work/$family" -czf "$dir/$file" ./debian-binary ./data.tar.gz ./control.tar.gz
		{
			cat "$work/$family/control/control"
			echo "Filename: $file"
			echo "Size: $(wc -c <"$dir/$file" | tr -d ' ')"
			echo "SHA256sum: $(sha256sum "$dir/$file" | cut -d' ' -f1)"
			echo
		} >"$dir/Packages"
		gzip -9nc "$dir/Packages" >"$dir/Packages.gz"
	done
done
if [ -n "$key" ]; then
	command -v openssl >/dev/null || apk add -q openssl
	openssl ec -in "$key" -pubout -out "$out/topologifi.pem" 2>/dev/null
fi
echo "built $version"
