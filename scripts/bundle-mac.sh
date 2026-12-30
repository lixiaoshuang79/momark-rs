#!/bin/bash
# 打包墨记原生版为 macOS .app、自动更新 ZIP 与手动安装 DMG。
#
# 产物：dist/墨记.app、dist/MoMark-<版本>-arm64.{zip,dmg}、dist/momark-skill.zip。
# 签名：默认 ad-hoc（仅本机验收）。设置 DEVELOPER_ID="Developer ID Application: …" 时用正式证书签名
# （hardened runtime）；再设置 NOTARY_PROFILE=<notarytool 钥匙串配置名> 时提交公证并装订票据。
set -euo pipefail
cd "$(dirname "$0")/.."
VER=${MOMARK_VERSION:-$(xargs < VERSION)}
FILE_VER=${VER// /-}
BUILD_VER=${VER%% *}
ICON_MD5=0d0ad1acd8fd90437599b4aa22ee0eba   # 墨记 logo 冻结基准，禁止改动

[ "$(md5 -q assets/AppIcon.icns)" = "$ICON_MD5" ] || { echo "图标 md5 不符，拒绝打包"; exit 1; }

cargo build --release -p momark -p momark-cli
APP="dist/墨记.app"
rm -rf "$APP" && mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp target/release/momark target/release/momark-cli "$APP/Contents/MacOS/"
mkdir -p "$APP/Contents/Resources/skills/momark"
cp skills/momark/SKILL.md "$APP/Contents/Resources/skills/momark/"
cp LICENSE LICENSE-APACHE NOTICE.md NOTICE-MERMAN.md "$APP/Contents/Resources/"
# 冻结原图是满幅方形，macOS 13–15 的启动台、访达和程序坞不会自动裁圆角：
# 打包时从冻结原图生成带圆角、留边和阴影的派生图标放进应用包（原图不改动）。
cargo run --quiet -p xtask -- macos-icon "$APP/Contents/Resources/AppIcon.icns"
# 公开构建只分发仓库内的字体和对应授权。
mkdir -p "$APP/Contents/Resources/fonts"
cp assets/fonts/{Geist.ttf,Newsreader.ttf,geist-OFL.txt,newsreader-OFL.txt} "$APP/Contents/Resources/fonts/"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>墨记</string>
  <key>CFBundleDisplayName</key><string>墨记</string>
  <key>CFBundleIdentifier</key><string>com.momark.native</string>
  <key>CFBundleVersion</key><string>${BUILD_VER}</string>
  <key>CFBundleShortVersionString</key><string>${VER}</string>
  <key>CFBundleExecutable</key><string>momark</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>CFBundleURLTypes</key><array><dict>
    <key>CFBundleURLName</key><string>墨记链接</string>
    <key>CFBundleURLSchemes</key><array><string>momark</string></array>
  </dict></array>
  <key>CFBundleDocumentTypes</key><array><dict>
    <key>CFBundleTypeName</key><string>Markdown</string>
    <key>CFBundleTypeRole</key><string>Editor</string>
    <key>LSHandlerRank</key><string>Alternate</string>
    <key>LSItemContentTypes</key><array><string>net.daringfireball.markdown</string><string>public.plain-text</string></array>
  </dict></array>
</dict></plist>
PLIST

if [ -n "${DEVELOPER_ID:-}" ]; then
  codesign --force --options runtime --timestamp -s "$DEVELOPER_ID" "$APP/Contents/MacOS/momark-cli"
  codesign --force --options runtime --timestamp -s "$DEVELOPER_ID" "$APP"
else
  codesign --force -s - "$APP/Contents/MacOS/momark-cli"
  codesign --force -s - "$APP"
fi
codesign --verify --strict "$APP"
# 应用包里的是派生圆角图标，应与冻结满幅原图不同。
[ -s "$APP/Contents/Resources/AppIcon.icns" ] && [ "$(md5 -q "$APP/Contents/Resources/AppIcon.icns")" != "$ICON_MD5" ]

ZIP="dist/MoMark-${FILE_VER}-arm64.zip"
rm -f "$ZIP"; ditto -c -k --keepParent "$APP" "$ZIP"
if [ -n "${DEVELOPER_ID:-}" ] && [ -n "${NOTARY_PROFILE:-}" ]; then
  xcrun notarytool submit "$ZIP" --keychain-profile "$NOTARY_PROFILE" --wait
  xcrun stapler staple "$APP"
  rm -f "$ZIP"; ditto -c -k --keepParent "$APP" "$ZIP"
fi
# 从最终签名、装订后的应用制盘。ULMO 只影响安装镜像，不改变自动更新 ZIP。
# 先写入可写镜像，收缩到最小后再转换：直接对目录用 hdiutil create 可能留下约 1 MB
# 未引用的空洞，安装包会平白多出约 1 MB。
WORK=$(mktemp -d "${TMPDIR:-/tmp}/momark-dmg.XXXXXX")
trap 'hdiutil detach -quiet "$WORK/volume" >/dev/null 2>&1 || true; rm -rf "$WORK"' EXIT
mkdir "$WORK/volume"
hdiutil create -quiet -fs HFS+ -volname "墨记 $VER" \
  -size "$(( $(du -sm "$APP" | cut -f1) + 16 ))m" "$WORK/writable.dmg"
hdiutil attach -quiet -readwrite -noverify -noautoopen -nobrowse \
  -mountpoint "$WORK/volume" "$WORK/writable.dmg"
ditto "$APP" "$WORK/volume/墨记.app"
ln -s /Applications "$WORK/volume/Applications"
hdiutil detach -quiet "$WORK/volume"
hdiutil resize -quiet -sectors min "$WORK/writable.dmg"
hdiutil convert -quiet "$WORK/writable.dmg" -format ULMO -o "$WORK/install.dmg"
hdiutil verify -quiet "$WORK/install.dmg"
DMG="${ZIP%.zip}.dmg"
mv -f "$WORK/install.dmg" "$DMG"
echo "app: $(du -sh "$APP" | cut -f1)  zip: $(du -h "$ZIP" | cut -f1)  dmg: $(du -h "$DMG" | cut -f1)"
echo "$APP"
# 只包含可导入的技能文件，方便多账号或客户端不跟随符号链接时手动安装。
SKILL_ZIP="$(dirname "$APP")/momark-skill.zip"
(cd "$APP/Contents/Resources/skills" && /usr/bin/zip -q -X - momark/SKILL.md) > "$SKILL_ZIP"
