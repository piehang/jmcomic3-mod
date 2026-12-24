#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$ROOT_DIR"

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"
export IPHONEOS_DEPLOYMENT_TARGET="14.0"
export APPLE_DEVELOPMENT_TEAM="${APPLE_DEVELOPMENT_TEAM:-0000000000}"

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
    bundle: {
      ...(base.bundle || {}),
      ...(ios.bundle || {}),
      iOS: {
        ...((base.bundle && base.bundle.iOS) || {}),
        ...((ios.bundle && ios.bundle.iOS) || {}),
        developmentTeam: process.env.APPLE_DEVELOPMENT_TEAM || "0000000000",
      },
    },
  };
  fs.writeFileSync("src-tauri/tauri.conf.json", JSON.stringify(merged, null, 2));
'

if [ ! -d "$ROOT_DIR/src-tauri/gen/apple" ]; then
  npx tauri ios init --ci --skip-targets-install
fi

npx tauri icon "$ROOT_DIR/src-tauri/icons/ios-icon-1024.png"

echo "==> 3. Patching iOS Info.plist & disabling Xcode signing in project.pbxproj"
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

PBXPROJ="$(find "$ROOT_DIR/src-tauri/gen/apple" -name "project.pbxproj" | head -n 1)"
if [ -n "$PBXPROJ" ]; then
  node -e '
    const fs = require("fs");
    const p = process.argv[1];
    let s = fs.readFileSync(p, "utf8");
    // Disable automatic code signing in every buildSettings block so unsigned archive succeeds
    s = s.replace(/CODE_SIGN_STYLE = [^;]+;/g, "CODE_SIGN_STYLE = Manual;");
    s = s.replace(/DEVELOPMENT_TEAM = [^;]+;/g, "DEVELOPMENT_TEAM = \"\";");
    s = s.replace(/buildSettings = \{/g, "buildSettings = {\n\t\t\t\tCODE_SIGNING_ALLOWED = NO;\n\t\t\t\tCODE_SIGNING_REQUIRED = NO;\n\t\t\t\tCODE_SIGN_IDENTITY = \"\";\n\t\t\t\tEXPANDED_CODE_SIGN_IDENTITY = \"\";");
    fs.writeFileSync(p, s, "utf8");
  ' "$PBXPROJ"
fi

echo "==> 4. Running tauri ios build (aarch64 release; export step allowed to skip when unsigned)"
rm -rf "$ROOT_DIR/Payload" "$OUT_IPA"
npx tauri ios build --target aarch64 --ci || true

echo "==> 5. Locating built .ipa or .app bundle"
BUILT_IPA="$(find "$ROOT_DIR/src-tauri/gen/apple/build" -name "*.ipa" 2>/dev/null | head -n 1 || true)"
if [ -n "$BUILT_IPA" ]; then
  cp "$BUILT_IPA" "$OUT_IPA"
else
  APP_BUNDLE="$(find "$ROOT_DIR/src-tauri/gen/apple/build" -name "*.app" -type d 2>/dev/null | head -n 1 || true)"
  if [ -z "$APP_BUNDLE" ]; then
    echo "ERROR: Neither .ipa nor .app found under src-tauri/gen/apple/build" >&2
    find "$ROOT_DIR/src-tauri/gen/apple" -maxdepth 4 >&2 || true
    exit 1
  fi
  echo "    Packaging unsigned .app: $APP_BUNDLE"
  mkdir -p "$ROOT_DIR/Payload"
  cp -R "$APP_BUNDLE" "$ROOT_DIR/Payload/"
  zip -qr9 -y "$OUT_IPA" Payload
  rm -rf "$ROOT_DIR/Payload"
fi

ls -lh "$OUT_IPA"
echo "iOS IPA build succeeded: $OUT_IPA"
