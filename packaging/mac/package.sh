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

# Apple silicon and Intel where rustup can add both; otherwise (Rust from
# Homebrew, say) whichever of the two this Rust can build.
targets=()
if command -v rustup >/dev/null; then
    rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
fi
sysroot="$(rustc --print sysroot)"
for t in aarch64-apple-darwin x86_64-apple-darwin; do
    if [ -d "$sysroot/lib/rustlib/$t/lib" ]; then targets+=("$t"); fi
done
if [ ${#targets[@]} -eq 0 ]; then
    echo "This Rust cannot build for macOS." >&2
    exit 1
fi
echo "Building for: ${targets[*]}" >&2
for t in "${targets[@]}"; do
    cargo build --release --locked -p motif-app --target "$t"
    # On a disk that ignores case, "motif" and "Motif" would be one file in
    # the same folder, so the command builds into a folder of its own.
    cargo build --release --locked -p motif-cli --target "$t" --target-dir target/cli
done

dist="$root/dist"
app="$dist/Motif.app"
rm -rf "$dist"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources/bin"

# One binary for both kinds of Mac.
bins() { for t in "${targets[@]}"; do echo "target/${2:-}$t/release/$1"; done; }
# shellcheck disable=SC2046
lipo -create -output "$app/Contents/MacOS/Motif" $(bins Motif)
# The `motif` command, kept apart from the app binary.
# shellcheck disable=SC2046
lipo -create -output "$app/Contents/Resources/bin/motif" $(bins motif cli/)
# Never the app twice.
if cmp -s "$app/Contents/Resources/bin/motif" "$app/Contents/MacOS/Motif"; then
    echo "bin/motif is the app, not the command-line tool" >&2
    exit 1
fi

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
kind="universal"
[ ${#targets[@]} -eq 1 ] && kind="${targets[0]%%-*}"
dmg="$dist/Motif-$version-$build-$kind.dmg"
hdiutil create -volname "Motif $version" -srcfolder "$stage" -ov -format UDZO "$dmg" >/dev/null
rm -rf "$stage"
(cd "$dist" && ditto -c -k --keepParent Motif.app "Motif-$version-$build-$kind.zip")

echo "$dmg"
