#!/bin/bash
# Build Motif.app (Apple silicon and Intel in one) and a disk image to copy
# to another Mac. Runs on macOS with Rust installed:
#
#     packaging/mac/package.sh            # writes dist/Motif-<version>.dmg
#
# The app is signed ad hoc, not with an Apple Developer ID, so the first time
# it opens on another Mac, Control-click it and choose Open (see the read-me
# in the disk image).
set -euo pipefail

cd "$(dirname "$0")/../.."
root="$(pwd)"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
build="$(git rev-parse --short HEAD 2>/dev/null || echo local)"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-12.0}"

targets=(aarch64-apple-darwin x86_64-apple-darwin)
rustup target add "${targets[@]}" >/dev/null
for t in "${targets[@]}"; do
    cargo build --release --locked -p motif-app -p motif-cli --target "$t"
done

dist="$root/dist"
app="$dist/Motif.app"
rm -rf "$dist"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/bin"

# One binary for both kinds of Mac.
lipo -create -output "$app/Contents/MacOS/Motif" \
    target/aarch64-apple-darwin/release/Motif target/x86_64-apple-darwin/release/Motif
# The `motif` command, kept apart from the app binary: on a disk that ignores
# case, "motif" and "Motif" are the same file.
lipo -create -output "$app/Contents/Resources/bin/motif" \
    target/aarch64-apple-darwin/release/motif target/x86_64-apple-darwin/release/motif

# Icon.
iconset="$dist/Motif.iconset"
mkdir -p "$iconset"
src="packaging/mac/icon-1024.png"
for s in 16 32 128 256 512; do
    sips -z $s $s "$src" --out "$iconset/icon_${s}x${s}.png" >/dev/null
    d=$((s * 2))
    sips -z $d $d "$src" --out "$iconset/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/Motif.icns"
rm -rf "$iconset"

sed -e "s/@VERSION@/$version/g" -e "s/@BUILD@/$build/g" \
    -e "s/@MINOS@/$MACOSX_DEPLOYMENT_TARGET/g" \
    packaging/mac/Info.plist >"$app/Contents/Info.plist"
printf 'APPL????' >"$app/Contents/PkgInfo"

# Ad hoc signature: needed for Apple silicon, and keeps the bundle whole.
codesign --force --sign - "$app/Contents/Resources/bin/motif"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

# Disk image: the app, a link to Applications, and the read-me.
stage="$dist/dmg"
mkdir -p "$stage"
cp -R "$app" "$stage/"
ln -s /Applications "$stage/Applications"
cp packaging/mac/README.txt "$stage/Read me first.txt"
dmg="$dist/Motif-$version-$build.dmg"
hdiutil create -volname "Motif $version" -srcfolder "$stage" -ov -format UDZO "$dmg" >/dev/null
rm -rf "$stage"
(cd "$dist" && ditto -c -k --keepParent Motif.app "Motif-$version-$build.zip")

echo "$dmg"
