#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
OUT_IPA="$ROOT_DIR/天堂-JMComic3-RS-v2.1.12-ios-arm64.ipa"
ORIG_CONF="$ROOT_DIR/src-tauri/tauri.conf.json"
BACKUP_CONF="$(mktemp)"

cp "$ORIG_CONF" "$BACKUP_CONF"
cleanup() {
  cp "$BACKUP_CONF" "$ORIG_CONF"
  rm -f "$BACKUP_CONF"
}
trap cleanup EXIT

echo "==> 1. Checking Rust aarch64-apple-ios target & npm dependencies"
rustup target add aarch64-apple-ios >/dev/null 2>&1 || true
if [ ! -d "$ROOT_DIR/node_modules/@tauri-apps/cli" ]; then
  npm install --no-audit --no-fund
fi

echo "==> 2. Applying iOS identifier (com.a7m3p9xv.t6qk2z9.ios) and opaque 1024px icon"
node -e '
  const fs = require("fs");
  const base = JSON.parse(fs.readFileSync("src-tauri/tauri.conf.json", "utf8"));
  const ios = JSON.parse(fs.readFileSync("src-tauri/tauri.ios.conf.json", "utf8"));
  const merged = {
    ...base,
    ...ios,
    bundle: { ...(base.bundle || {}), ...(ios.bundle || {}) },
  };
  fs.writeFileSync("src-tauri/tauri.conf.json", JSON.stringify(merged, null, 2));
'

if [ ! -d "$ROOT_DIR/src-tauri/gen/apple" ]; then
  npx tauri ios init --ci --skip-targets-install
fi

npx tauri icon "$ROOT_DIR/src-tauri/icons/ios-icon-1024.png"

echo "==> 3. Patching iOS Info.plist (display name, ATS, orientations, deployment target)"
INFO_PLIST="$(find "$ROOT_DIR/src-tauri/gen/apple" -name "Info.plist" -path "*_iOS*" | head -n 1)"
if [ -n "$INFO_PLIST" ]; then
  /usr/libexec/PlistBuddy -c "Set :CFBundleDisplayName 天堂" "$INFO_PLIST" 2>/dev/null \
    || /usr/libexec/PlistBuddy -c "Add :CFBundleDisplayName string 天堂" "$INFO_PLIST"
  /usr/libexec/PlistBuddy -c "Set :ITSAppUsesNonExemptEncryption false" "$INFO_PLIST" 2>/dev/null \
    || /usr/libexec/PlistBuddy -c "Add :ITSAppUsesNonExemptEncryption bool false" "$INFO_PLIST"
  /usr/libexec/PlistBuddy -c "Add :NSAppTransportSecurity dict" "$INFO_PLIST" 2>/dev/null || true
  /usr/libexec/PlistBuddy -c "Set :NSAppTransportSecurity:NSAllowsArbitraryLoads true" "$INFO_PLIST" 2>/dev/null \
    || /usr/libexec/PlistBuddy -c "Add :NSAppTransportSecurity:NSAllowsArbitraryLoads bool true" "$INFO_PLIST"
fi

echo "==> 4. Building unsigned ARM64 .app via xcodebuild (no paid Apple Developer cert needed)"
XCODEPROJ="$(find "$ROOT_DIR/src-tauri/gen/apple" -maxdepth 2 -name "*.xcodeproj" | head -n 1)"
if [ -z "$XCODEPROJ" ]; then
  echo "ERROR: Xcode project not found under src-tauri/gen/apple" >&2
  exit 1
fi

SCHEME="$(xcodebuild -list -project "$XCODEPROJ" | awk '/Schemes:/{flag=1;next} flag && /_iOS/{gsub(/^[ \t]+|[ \t]+$/,""); print; exit}')"
if [ -z "$SCHEME" ]; then
  SCHEME="jmcomic3-rs_iOS"
fi
echo "    Project: $XCODEPROJ | Scheme: $SCHEME"

DD_DIR="$ROOT_DIR/build-ios-dd"
rm -rf "$DD_DIR" "$ROOT_DIR/Payload" "$OUT_IPA"

xcodebuild \
  -project "$XCODEPROJ" \
  -scheme "$SCHEME" \
  -configuration release \
  -sdk iphoneos \
  -arch arm64 \
  -derivedDataPath "$DD_DIR" \
  IPHONEOS_DEPLOYMENT_TARGET=14.0 \
  CODE_SIGN_IDENTITY="" \
  CODE_SIGNING_REQUIRED=NO \
  CODE_SIGNING_ALLOWED=NO \
  AD_HOC_CODE_SIGNING_ALLOWED=YES \
  ONLY_ACTIVE_ARCH=NO \
  build

APP_BUNDLE="$(find "$DD_DIR/Build/Products/release-iphoneos" -maxdepth 1 -name "*.app" | head -n 1)"
if [ -z "$APP_BUNDLE" ]; then
  echo "ERROR: Built .app bundle not found in $DD_DIR/Build/Products/release-iphoneos" >&2
  exit 1
fi

echo "==> 5. Packaging IPA: $OUT_IPA"
mkdir -p "$ROOT_DIR/Payload"
cp -R "$APP_BUNDLE" "$ROOT_DIR/Payload/"
zip -qr9 -y "$OUT_IPA" Payload
rm -rf "$ROOT_DIR/Payload" "$DD_DIR"

ls -lh "$OUT_IPA"
echo "iOS IPA build succeeded: $OUT_IPA"
