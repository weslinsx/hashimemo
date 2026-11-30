#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)}
TOOL=${APPIMAGETOOL:-appimagetool}

if [ "${SKIP_BUILD:-0}" != "1" ]; then
  cargo build --release --bin hashimemo-app
fi
mkdir -p release

APPDIR="$PWD/target/AppDir"
rm -rf "$APPDIR"
mkdir -p "$APPDIR/usr/bin"
cp target/release/hashimemo-app "$APPDIR/usr/bin/"
cp assets/app-256.png "$APPDIR/hashimemo.png"
chmod +x "$APPDIR/usr/bin/hashimemo-app"
ln -sf usr/bin/hashimemo-app "$APPDIR/AppRun"

cat > "$APPDIR/hashimemo.desktop" <<EOF
[Desktop Entry]
Name=HashiMemo
Exec=hashimemo-app
Icon=hashimemo
Type=Application
Terminal=false
Categories=Utility;TextEditor;
EOF

cp packaging/linux/com.weslinsx.hashimemo.desktop "$APPDIR/com.weslinsx.hashimemo.desktop"

ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 VERSION="$VERSION" \
  "$TOOL" "$APPDIR" "release/HashiMemo-${VERSION}-x86_64.AppImage"
echo "AppImage: release/HashiMemo-${VERSION}-x86_64.AppImage"
