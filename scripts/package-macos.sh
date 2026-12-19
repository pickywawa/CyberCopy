#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
app="${OUTPUT_DIR:-dist}/CyberCopy.app"
export MACOSX_DEPLOYMENT_TARGET=13.0
if [[ "${UNIVERSAL:-0}" == 1 ]]; then
  cargo build --locked --release --bin cybercopy --target aarch64-apple-darwin --target x86_64-apple-darwin
  lipo -create target/{aarch64,x86_64}-apple-darwin/release/cybercopy -output target/universal
  bin=target/universal
else
  cargo build --locked --release --bin cybercopy
  bin=target/release/cybercopy
fi
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" target/CyberCopy.iconset
cargo run --locked --quiet --release --example icon
iconutil -c icns target/CyberCopy.iconset -o "$app/Contents/Resources/CyberCopy.icns"
cp packaging/Info.plist "$app/Contents/"
install -m 755 "$bin" "$app/Contents/MacOS/CyberCopy"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$PWD/$app"
