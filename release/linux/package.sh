#!/usr/bin/env bash
# Native Rust packages: an AppImage with bundled libraries, and a system-managed deb.
set -euo pipefail
target="${1:?a Rust target triple is required}"
[[ "$target" == x86_64-unknown-linux-gnu ]] || { echo "unsupported Linux target: $target" >&2; exit 1; }
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"
version="$(node release/common/version.mjs)"
deb_version="${version//-/~}"
release="$root/target/$target/release"
bundle="$release/bundle"
tools="$root/target/release-tools"
stem="Momark-$version-linux-x64"
workdir="$(mktemp -d)"
trap 'rm -rf "$workdir"' EXIT
appdir="$workdir/momark.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/256x256/apps"
install -m755 "$release/momark" "$release/momark-cli" "$appdir/usr/bin/"
install -Dm644 skills/momark/SKILL.md "$appdir/usr/share/momark/skills/momark/SKILL.md"
install -m644 "$bundle/icons/momark.png" "$appdir/usr/share/icons/hicolor/256x256/apps/momark.png"
install -m644 release/linux/momark.desktop "$appdir/usr/share/applications/momark.desktop"
desktop-file-validate "$appdir/usr/share/applications/momark.desktop"

# Keep the deb independent of AppImage's patched RPATHs and bundled libraries.
deb="$workdir/deb"
mkdir -p "$deb/DEBIAN" "$deb/usr/share/doc/momark" "$bundle/deb" "$bundle/appimage"
cp -a "$appdir/usr" "$deb/"
# File manager context menus and the momark:// link handler belong to the installed package only: the
# AppImage installs nothing.
install -m644 release/linux/momark-url-handler.desktop "$deb/usr/share/applications/"
desktop-file-validate "$deb/usr/share/applications/momark-url-handler.desktop"
install -Dm644 release/linux/file-manager/momark-open-file.desktop release/linux/file-manager/momark-open-folder.desktop \
  -t "$deb/usr/share/kio/servicemenus"
install -Dm644 release/linux/file-manager/*.nemo_action -t "$deb/usr/share/nemo/actions"
install -m644 LICENSE LICENSE-APACHE NOTICE.md "$deb/usr/share/doc/momark/"
cat > "$deb/DEBIAN/control" <<EOF
Package: momark
Version: $deb_version
Section: editors
Priority: optional
Architecture: amd64
Maintainer: Momark Contributors <https://github.com/lixiaoshuang79/momark-rs>
Homepage: https://github.com/lixiaoshuang79/momark-rs
Depends: libc6 (>= 2.39), libgcc-s1, fontconfig, fonts-dejavu-core, libxkbcommon0, libxkbcommon-x11-0, libx11-6, libx11-xcb1, libxcb1, libxcursor1, libxi6, libxrandr2, libwayland-client0
Description: A local-first Markdown writing app
 A native Rust workspace for writing, searching, and previewing local files.
EOF
dpkg-deb --root-owner-group --build "$deb" "$bundle/deb/$stem.deb"

APPIMAGE_EXTRACT_AND_RUN=1 "$tools/linuxdeploy.AppImage" --appimage-extract-and-run \
  --appdir "$appdir" --executable "$appdir/usr/bin/momark" \
  --desktop-file "$appdir/usr/share/applications/momark.desktop" \
  --icon-file "$appdir/usr/share/icons/hicolor/256x256/apps/momark.png" \
  --exclude-library 'libwayland-*' 2>&1 | tee "${LINUXDEPLOY_DEBUG_LOG:-$workdir/linuxdeploy.log}"
install -Dm644 LICENSE LICENSE-APACHE NOTICE.md -t "$appdir/usr/share/doc/momark"
rm -f "$appdir/AppRun"
install -m755 release/linux/AppRun "$appdir/AppRun"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tools/appimagetool.AppImage" --appimage-extract-and-run \
  --runtime-file "$tools/runtime-x86_64" "$appdir" "$bundle/appimage/$stem.AppImage"
