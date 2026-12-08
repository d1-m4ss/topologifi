#!/bin/sh
# Builds the apk packages and, given a key, the signed index of the package feed.
# Runs inside an Alpine container (apk-tools 3) as root, so that the files in the
# packages belong to root:
#   docker run --rm -v "$PWD:/src:ro" -v "$PWD/dist:/out" alpine:3.25 \
#     sh /src/tools/build-feed.sh /out/topologifi /out/feed [/path/to/key.pem]
# Output: <out>/apk/<arch>/luci-app-topologifi-<version>.apk, and with a key also
# <out>/apk/<arch>/packages.adb and <out>/topologifi.pem (the public key).
# PKG_RELEASE=<n> sets the package release number, 1 by default.
set -eu
binary=${1:?binary} out=${2:?output directory} key=${3:-}
src=$(cd "$(dirname "$0")/.." && pwd)
ARCHES='aarch64_cortex-a53 aarch64_cortex-a72 aarch64_cortex-a76 aarch64_generic'
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$src/Cargo.toml" | head -n1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
version=$version-r${PKG_RELEASE:-1}

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$root/www/luci-static/resources/topologifi/devices" "$root/usr/libexec/rpcd"
cp -r "$src/root/." "$root/"
cp -r "$src/htdocs/." "$root/www/"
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
echo "built $version"
