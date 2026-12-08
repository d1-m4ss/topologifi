#!/bin/sh
# Builds the packages for both package managers and, given a key, the signed apk
# index. Runs inside an Alpine container (apk-tools 3) as root, so that the files
# in the packages belong to root:
#   docker run --rm -v "$PWD:/src:ro" -v "$PWD/dist:/out" alpine:3.25 \
#     sh /src/tools/build-feed.sh /out/topologifi /out/feed [/path/to/key.pem]
# Output: <out>/apk/<arch>/luci-app-topologifi-<version>.apk (OpenWrt 25.12+),
# with a key also <out>/apk/<arch>/packages.adb and <out>/topologifi.pem;
# <out>/opkg/<arch>/ with the ipk and its Packages index (OpenWrt 24.10), which
# tools/sign-opkg.sh signs. The public half of that key is
# keys/topologifi-opkg.pub, or the file named by OPKG_PUB.
# PKG_RELEASE=<n> sets the package release number, 1 by default.
set -eu
binary=${1:?binary} out=${2:?output directory} key=${3:-}
src=$(cd "$(dirname "$0")/.." && pwd)
ARCHES='aarch64_cortex-a53 aarch64_cortex-a72 aarch64_cortex-a76 aarch64_generic'
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$src/Cargo.toml" | head -n1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
version=$version-r${PKG_RELEASE:-1}
pub=${OPKG_PUB:-$src/keys/topologifi-opkg.pub}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
root=$work/root
mkdir -p "$root/www/luci-static/resources/topologifi/devices" "$root/usr/libexec/rpcd" "$root/usr/share/licenses/luci-app-topologifi"
cp -r "$src/root/." "$root/"
cp -r "$src/htdocs/." "$root/www/"
cp "$src/LICENSE" "$src/NOTICE" "$root/usr/share/licenses/luci-app-topologifi/"
cp "$binary" "$root/usr/libexec/rpcd/topologifi"
find "$root" \( -name .DS_Store -o -name '._*' \) -delete
find "$root" -type d -exec chmod 755 {} +
find "$root" -type f -exec chmod 644 {} +
chmod 755 "$root/usr/libexec/rpcd/topologifi"
chown -R 0:0 "$root"

for arch in $ARCHES; do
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
if [ -n "$key" ]; then
	command -v openssl >/dev/null || apk add -q openssl
	openssl ec -in "$key" -pubout -out "$out/topologifi.pem" 2>/dev/null
fi

# OpenWrt 24.10. Its sysupgrade must keep the feed's key; opkg names the key file
# after the key number inside it.
cp -a "$root" "$work/ipk-root"
if [ -f "$pub" ]; then
	number=$(sed -n 2p "$pub" | base64 -d | head -c 10 | tail -c 8 | od -An -tx1 | tr -d ' \n')
	printf '/etc/opkg/keys/%s\n' "$number" >>"$work/ipk-root/lib/upgrade/keep.d/luci-app-topologifi"
	mkdir -p "$out"
	cp "$pub" "$out/topologifi-opkg.pub"
fi
size=$(find "$work/ipk-root" -type f -exec cat {} + | wc -c | tr -d ' ')
mkdir -p "$work/control"
cp "$src/tools/post-change.sh" "$work/control/postinst"
cp "$src/tools/post-remove.sh" "$work/control/postrm"
chmod 755 "$work/control/postinst" "$work/control/postrm"
tar -C "$work/ipk-root" -czf "$work/data.tar.gz" .
echo 2.0 >"$work/debian-binary"
for arch in $ARCHES; do
	dir=$out/opkg/$arch
	rm -rf "$dir"
	mkdir -p "$dir"
	cat >"$work/control/control" <<-CONTROL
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
	tar -C "$work/control" -czf "$work/control.tar.gz" .
	file=luci-app-topologifi_${version}_$arch.ipk
	tar -C "$work" -czf "$dir/$file" ./debian-binary ./data.tar.gz ./control.tar.gz
	{
		cat "$work/control/control"
		echo "Filename: $file"
		echo "Size: $(wc -c <"$dir/$file" | tr -d ' ')"
		echo "SHA256sum: $(sha256sum "$dir/$file" | cut -d' ' -f1)"
		echo
	} >"$dir/Packages"
	gzip -9nc "$dir/Packages" >"$dir/Packages.gz"
done
echo "built $version"
