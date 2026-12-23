#!/usr/bin/env bash
# Build and package PDFXI for the system this runs on.
#
#   Linux:  target/package/pdfxi_<version>_amd64.deb
#   macOS:  target/package/PDFXI-<version>-macos-<x86_64|arm64>.dmg
#
# Usage: bash scripts/package-unix.sh [--skip-build] [--target <rust-target>]
#
# PDFium is one pinned release, checked by SHA-256 before it is unpacked. The
# macOS app is signed ad hoc: that is no Apple identity, so macOS warns on the
# first start. Nothing is installed or published by this script.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"
skip_build=0
target=""
while [ $# -gt 0 ]; do
  case "$1" in
    --skip-build) skip_build=1 ;;
    --target) target="${2:?--target needs a value}"; shift ;;
    *) echo "unknown option: $1" >&2; exit 2 ;;
  esac
  shift
done
system="$(uname -s)"
[ -n "$target" ] || target="$(rustc -vV | sed -n 's/^host: //p')"

pdfium_tag='chromium%2F8165'
case "$target" in
  x86_64-unknown-linux-gnu)
    pdfium_asset=pdfium-linux-x64.tgz; library=libpdfium.so
    pdfium_sha256=ba7865e16c0271daab75256790be06c26272190afe6e2a70eae0bb39bb99089c ;;
  x86_64-apple-darwin)
    pdfium_asset=pdfium-mac-x64.tgz; library=libpdfium.dylib; arch=x86_64
    pdfium_sha256=07285915b564e46a432a9909dbc1f15892885ca6489e3faeefc70dee77ed371a ;;
  aarch64-apple-darwin)
    pdfium_asset=pdfium-mac-arm64.tgz; library=libpdfium.dylib; arch=arm64
    pdfium_sha256=112e74d717f3e0310273b70f3c8780e8a61ff11b34834124465c8305c841d350 ;;
  *) echo "no package is defined for $target" >&2; exit 2 ;;
esac

sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d' ' -f1; }
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -1)"
build="${CARGO_TARGET_DIR:-$root/target}"
out="$root/target/package"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$out" "$work/pdfium"

archive="${PDFIUM_ARCHIVE:-$work/$pdfium_asset}"
[ -f "$archive" ] || curl -fsSL -o "$archive" \
  "https://github.com/bblanchon/pdfium-binaries/releases/download/$pdfium_tag/$pdfium_asset"
actual="$(sha256 "$archive")"
[ "$actual" = "$pdfium_sha256" ] || { echo "PDFium SHA-256 mismatch: $actual" >&2; exit 1; }
tar -xzf "$archive" -C "$work/pdfium"

if [ "$skip_build" = 0 ]; then
  # The pinned PDFium library needs macOS 13.
  export MACOSX_DEPLOYMENT_TARGET=13.0
  cargo build --release --locked --target "$target" -p pdfxi-app -p pdfxi-cli \
    --features pdfxi-app/ui,pdfxi-app/pdfium,pdfxi-cli/pdfium
fi
bin="$build/$target/release"

# The files every package carries: notices and the user guide that Help opens.
shared() {
  mkdir -p "$1/docs" "$1/pdfium-licenses"
  cp LICENSE NOTICE README.md docs/THIRD_PARTY.md "$1/"
  cp docs/user-guide.html "$1/docs/"
  cp "$work/pdfium/LICENSE" "$1/pdfium-licenses/"
  [ ! -d "$work/pdfium/licenses" ] || cp -R "$work/pdfium/licenses/." "$1/pdfium-licenses/"
}

if [ "$system" = Linux ]; then
  package="$work/deb"
  lib="$package/usr/lib/pdfxi"
  mkdir -p "$lib" "$package/usr/bin" "$package/DEBIAN" "$package/usr/share/applications" \
    "$package/usr/share/icons/hicolor/256x256/apps" "$package/usr/share/doc/pdfxi"
  install -m 755 "$bin/pdfxi" "$bin/pdfxi-ui" "$lib/"
  install -m 644 "$work/pdfium/lib/$library" "$lib/"
  shared "$lib"
  ln -s ../lib/pdfxi/pdfxi "$package/usr/bin/pdfxi"
  ln -s ../lib/pdfxi/pdfxi-ui "$package/usr/bin/pdfxi-ui"
  install -m 644 packaging/linux/pdfxi.desktop "$package/usr/share/applications/"
  install -m 644 packaging/pdfxi.png "$package/usr/share/icons/hicolor/256x256/apps/pdfxi.png"
  install -m 644 LICENSE "$package/usr/share/doc/pdfxi/copyright"
  # Libraries found by the linker, then those the window code opens by name.
  mkdir -p "$work/debian"; : > "$work/debian/control"
  linked="$(cd "$work" && dpkg-shlibdeps -O --ignore-missing-info "$lib/pdfxi" "$lib/pdfxi-ui" "$lib/$library" 2>/dev/null | sed -n 's/^shlibs:Depends=//p')"
  [ -n "$linked" ] || { echo "dpkg-shlibdeps found no libraries" >&2; exit 1; }
  size="$(du -sk "$package/usr" | cut -f1)"
  cat > "$package/DEBIAN/control" <<CONTROL
Package: pdfxi
Version: $version
Architecture: amd64
Maintainer: PDFXI contributors <noreply@github.com>
Installed-Size: $size
Depends: $linked, libgl1, libegl1, libx11-6, libx11-xcb1, libxcursor1, libxi6, libxrandr2, libxkbcommon0, libxkbcommon-x11-0, libwayland-client0
Recommends: cups-client, xdg-desktop-portal, xdg-utils
Section: text
Priority: optional
Homepage: https://github.com/chucky747/pdfxi
Description: View, comment on, fill in and edit PDF files
 PDFXI is an open-source PDF viewer and editor with a command-line tool.
CONTROL
  file="$out/pdfxi_${version}_amd64.deb"
  find "$package" -type d -exec chmod 755 {} +
  dpkg-deb --root-owner-group --build "$package" "$file"
else
  app="$work/dmg/PDFXI.app"
  mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$work/PDFXI.iconset"
  install -m 755 "$bin/pdfxi" "$bin/pdfxi-ui" "$app/Contents/MacOS/"
  install -m 755 "$work/pdfium/lib/$library" "$app/Contents/MacOS/"
  shared "$app/Contents/Resources"
  sed "s/@VERSION@/$version/g" packaging/macos/Info.plist > "$app/Contents/Info.plist"
  for size in 16 32 128 256; do
    sips -z $size $size packaging/pdfxi.png --out "$work/PDFXI.iconset/icon_${size}x${size}.png" >/dev/null
  done
  sips -z 32 32 packaging/pdfxi.png --out "$work/PDFXI.iconset/icon_16x16@2x.png" >/dev/null
  sips -z 64 64 packaging/pdfxi.png --out "$work/PDFXI.iconset/icon_32x32@2x.png" >/dev/null
  sips -z 256 256 packaging/pdfxi.png --out "$work/PDFXI.iconset/icon_128x128@2x.png" >/dev/null
  iconutil -c icns "$work/PDFXI.iconset" -o "$app/Contents/Resources/PDFXI.icns"
  for code in "$library" pdfxi; do codesign --force --sign - "$app/Contents/MacOS/$code"; done
  codesign --force --sign - "$app"
  codesign --verify --deep --strict "$app"
  ln -s /Applications "$work/dmg/Applications"
  file="$out/PDFXI-$version-macos-$arch.dmg"
  hdiutil create -quiet -ov -volname "PDFXI $version" -srcfolder "$work/dmg" -format UDZO "$file"
fi
printf '%s  %s\n' "$(sha256 "$file")" "$(basename "$file")" > "$file.sha256"
cat "$file.sha256"
