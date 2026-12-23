#!/bin/bash
# Build dist/kollamity_<VERSION>_x86_64.flatpak.
#
# Needs flatpak-builder, and the SDK, runtime and Rust extension named in the manifest. To fetch those
# that are missing from Flathub, for this user only: INSTALL_DEPS=1 tools/build-flatpak.sh
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

id=net.lemche.kollamity
version=$(cat VERSION)
work=target/flatpak
command -v flatpak-builder > /dev/null || { echo "flatpak-builder not installed: sudo apt install flatpak-builder" >&2; exit 1; }
grep -q "<release version=\"$version\"" "packaging/$id.metainfo.xml" || { echo "packaging/$id.metainfo.xml has no release $version" >&2; exit 1; }

options=()
if [[ -n ${INSTALL_DEPS:-} ]]; then
  flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
  options=(--user --install-deps-from=flathub)
fi

mkdir -p "$work" dist
rm -f dist/*.flatpak
python3 -I tools/flatpak-sources.py > "$work/cargo-sources.json"
flatpak-builder "${options[@]}" --force-clean --disable-rofiles-fuse --state-dir="$work/state" \
  --repo="$work/repo" "$work/build" "packaging/$id.yaml"
flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$work/repo" "dist/kollamity_${version}_x86_64.flatpak" "$id" stable
