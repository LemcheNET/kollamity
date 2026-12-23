#!/bin/bash
# Build dist/kollamity_<VERSION>_amd64.deb. NFPM=<path> chooses the nfpm program.
#
# The package needs at least the libraries of the Ubuntu release it is built on. It must not need one
# exact version of Qt; tools/qt/qmlcachegen sees to that.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

nfpm=${NFPM:-nfpm}
command -v "$nfpm" > /dev/null || { echo "nfpm not installed; see https://nfpm.goreleaser.com" >&2; exit 1; }
programs=(target/release/kollamity)

cargo build --locked --release -p kollamity
mkdir -p dist
rm -f dist/*.deb
python3 -I tools/third-party.py > dist/THIRD-PARTY.txt

# dpkg-shlibdeps wants a source package around it.
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
mkdir "$work/debian"
printf 'Source: kollamity\n\nPackage: kollamity\nArchitecture: any\n' > "$work/debian/control"
libraries=$(cd "$work" && dpkg-shlibdeps -O "${programs[@]/#/$OLDPWD/}" 2> "$work/log" | sed -n 's/^shlibs:Depends=//p') || { cat "$work/log" >&2; exit 1; }
[[ $libraries == *libqt6qml6* ]] || { echo "the libraries look wrong: $libraries" >&2; exit 1; }
[[ $libraries != *private-abi* ]] || { echo "the program uses Qt's private interface, see tools/qt/qmlcachegen: $libraries" >&2; exit 1; }
sed "s/@LIBRARIES@/$libraries/" packaging/nfpm.yaml > "$work/nfpm.yaml"

VERSION=$(cat VERSION) "$nfpm" package --config "$work/nfpm.yaml" --packager deb --target dist/
