#!/bin/sh
# Собирает Vigil.app для этого Mac: sh scripts/mac-app.sh [папка для результата]
# Подпись локальная: программа запускается на этом компьютере, для раздачи другим нужна подпись Apple Developer.
set -eu
cd "$(dirname "$0")/.."
OUT="${1:-dist}"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARGET="${CARGO_TARGET_DIR:-target}"
cargo build --release --locked
APP="$OUT/Vigil.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$TARGET/release/vigil" "$APP/Contents/MacOS/Vigil"
# Перевод средствами macOS доступен только из Swift. Без компилятора Swift сборка обойдётся без него.
if command -v swiftc >/dev/null 2>&1; then
  swiftc -O -parse-as-library -target "$(uname -m)-apple-macos13.0" -o "$APP/Contents/MacOS/vigil-translate" mac/translate.swift
  codesign --force --sign - "$APP/Contents/MacOS/vigil-translate"
fi
cp -R licenses "$APP/Contents/Resources/licenses"
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT
mkdir "$TMP/vigil.iconset"
sips -s format png assets/vigil.ico --out "$TMP/icon.png" >/dev/null
for n in 16 32 128 256 512; do
  sips -z $n $n "$TMP/icon.png" --out "$TMP/vigil.iconset/icon_${n}x${n}.png" >/dev/null
  sips -z $((n * 2)) $((n * 2)) "$TMP/icon.png" --out "$TMP/vigil.iconset/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$TMP/vigil.iconset" -o "$APP/Contents/Resources/vigil.icns"
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>Vigil</string>
  <key>CFBundleDisplayName</key><string>Vigil</string>
  <key>CFBundleIdentifier</key><string>app.vigil.browser</string>
  <key>CFBundleExecutable</key><string>Vigil</string>
  <key>CFBundleIconFile</key><string>vigil</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>CFBundleDevelopmentRegion</key><string>ru</string>
  <key>LSMinimumSystemVersion</key><string>12.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoads</key><true/></dict>
  <key>NSCameraUsageDescription</key><string>Камеру просит открытый сайт.</string>
  <key>NSMicrophoneUsageDescription</key><string>Микрофон просит открытый сайт.</string>
  <key>NSAudioCaptureUsageDescription</key><string>Vigil слушает звук только своих страниц, чтобы переводить видео без субтитров.</string>
  <key>NSSpeechRecognitionUsageDescription</key><string>Vigil распознаёт речь из видео на этом Mac, чтобы её перевести. В интернет звук не отправляется.</string>
  <key>CFBundleURLTypes</key><array><dict><key>CFBundleURLName</key><string>Web</string><key>CFBundleURLSchemes</key><array><string>http</string><string>https</string></array></dict></array>
  <key>LSApplicationCategoryType</key><string>public.app-category.productivity</string>
  <key>NSLocationWhenInUseUsageDescription</key><string>Местоположение просит открытый сайт.</string>
</dict></plist>
PLIST
codesign --force --sign - "$APP"
echo "$APP"
