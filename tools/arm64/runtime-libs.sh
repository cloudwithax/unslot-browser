#!/usr/bin/env bash
# Stage the fontconfig chain for firmware that ships none.
#
#   runtime-libs.sh <lib-dir> <licence-dir>
#
# Debian buster: its glibc is within the floor, its libraries stripped.
set -euxo pipefail

out=${1:?usage: runtime-libs.sh <lib-dir> <licence-dir>}
licences=${2:?usage: runtime-libs.sh <lib-dir> <licence-dir>}
mkdir -p "$out" "$licences"
# Absolute: the extraction below runs in a temp dir.
out=$(cd "$out" && pwd)
licences=$(cd "$licences" && pwd)

pool=https://archive.debian.org/debian/pool/main
work=$(mktemp -d)
cd "$work"
curl --retry 5 -fsSLO "$pool/f/fontconfig/libfontconfig1_2.13.1-2_arm64.deb"
curl --retry 5 -fsSLO "$pool/e/expat/libexpat1_2.2.6-2+deb10u4_arm64.deb"
curl --retry 5 -fsSLO "$pool/u/util-linux/libuuid1_2.33.1-0.1_arm64.deb"
# From the arm64 package index of Debian buster.
sha256sum -c - <<'SUMS'
75e63900fe40ab9e5d1e1f58458c40330f9cff9805b92749c44d54b1ac1da8a4  libfontconfig1_2.13.1-2_arm64.deb
35469262108a91a75d38fefb46e4bdf3f3b99351792a2c0f73339d2d53adb93d  libexpat1_2.2.6-2+deb10u4_arm64.deb
28d3a69bae1bdc9185e70d97214773a563a7f8a72682b2deef394a4f7c9c79b8  libuuid1_2.33.1-0.1_arm64.deb
SUMS
# `ar`: packaging also runs on non-Debian hosts.
mkdir -p "$work/x"
for f in *.deb; do
  ar x "$f"
  tar -xf data.tar.* -C "$work/x"
  rm -f data.tar.* control.tar.* debian-binary
done

# By name: the packages also carry an unused wide-character expat.
for name in libfontconfig.so.1 libexpat.so.1 libuuid.so.1; do
  real=$(readlink -f "$(find "$work/x" -name "$name" | head -1)")
  # Copied under the soname: FAT32 has no links.
  cp -a "$real" "$out/$name"
done
for pkg in libfontconfig1 libexpat1 libuuid1; do
  cp "$work/x/usr/share/doc/$pkg/copyright" "$licences/$pkg.txt"
done
cd /
rm -rf "$work"

ls -la "$out"
