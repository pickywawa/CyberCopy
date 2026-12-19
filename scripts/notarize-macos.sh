#!/bin/bash
# Sign a local release with an explicit Developer ID in an ephemeral keychain.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."
: "${CERT_DIR:?}" "${SIGNING_IDENTITY:?}" "${APPLE_API_ISSUER:?}" "${APPLE_API_KEY:?}"
app=dist/release/CyberCopy.app
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
key_id=$(basename "$APPLE_API_KEY" .p8)
tmp=$(mktemp -d)
chain="$tmp/sign.keychain-db"
cleanup() {
  security delete-keychain "$chain" >/dev/null 2>&1 || true
  rmdir "$tmp" 2>/dev/null || true
}
trap cleanup EXIT
password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$chain"
security unlock-keychain -p "$password" "$chain"
security import "$CERT_DIR/developer-id.p12" -k "$chain" -P "$(cat "$CERT_DIR/p12.pass")" -T /usr/bin/codesign
security import "$CERT_DIR/g2.pem" -k "$chain" 2>/dev/null || true
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$chain" >/dev/null
security find-identity -v -p codesigning "$chain" | grep -F "$SIGNING_IDENTITY"
codesign --force --keychain "$chain" --sign "$SIGNING_IDENTITY" --timestamp --options runtime "$app"
codesign --verify --deep --strict "$app"
zip="dist/release/CyberCopy-$version-macOS-universal.zip"
ditto -c -k --keepParent "$app" "$zip"
xcrun notarytool submit "$zip" --key "$APPLE_API_KEY" --key-id "${key_id#AuthKey_}" --issuer "$APPLE_API_ISSUER" --wait
xcrun stapler staple "$app"
xcrun stapler validate "$app"
spctl --assess --type execute --verbose=4 "$app"
ditto -c -k --keepParent "$app" "$zip"
(cd dist/release && shasum -a 256 "$(basename "$zip")" >SHA256SUMS)
