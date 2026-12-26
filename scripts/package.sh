#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
ARCH_DEB="amd64"
ARCH_APP="x86_64"
BIN_PATH="target/release/tetherust"
DIST_DIR="$ROOT_DIR/dist"
BUILD_DIR="$ROOT_DIR/target/package-staging"

SKIP_BUILD=0
FETCH_APPIMAGETOOL=0

for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=1 ;;
    --fetch-appimagetool) FETCH_APPIMAGETOOL=1 ;;
    *)
      echo "Unknown option: $arg" >&2
      echo "Usage: $0 [--skip-build] [--fetch-appimagetool]" >&2
      exit 1
      ;;
  esac
done

if [ "$SKIP_BUILD" -eq 0 ]; then
  cargo build --release
fi

if [ ! -f "$BIN_PATH" ]; then
  echo "Release binary not found at $BIN_PATH" >&2
  exit 1
fi

rm -rf "$BUILD_DIR"
mkdir -p "$DIST_DIR" "$BUILD_DIR"

# 1. Standalone Linux tarball
TAR_STAGE="$BUILD_DIR/tetherust-${VERSION}-linux-${ARCH_APP}"
mkdir -p "$TAR_STAGE"
cp "$BIN_PATH" "$TAR_STAGE/tetherust"
chmod 755 "$TAR_STAGE/tetherust"
cp README.md LICENSE "$TAR_STAGE/"
tar -C "$BUILD_DIR" -czf "$DIST_DIR/tetherust-${VERSION}-linux-${ARCH_APP}.tar.gz" "tetherust-${VERSION}-linux-${ARCH_APP}"
echo "Built: dist/tetherust-${VERSION}-linux-${ARCH_APP}.tar.gz"

# 2. Debian package (.deb)
if command -v dpkg-deb >/dev/null 2>&1; then
  DEB_STAGE="$BUILD_DIR/deb"
  mkdir -p \
    "$DEB_STAGE/DEBIAN" \
    "$DEB_STAGE/usr/bin" \
    "$DEB_STAGE/usr/share/applications" \
    "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps" \
    "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps"

  cp "$BIN_PATH" "$DEB_STAGE/usr/bin/tetherust"
  chmod 755 "$DEB_STAGE/usr/bin/tetherust"
  cp assets/tetherust.desktop "$DEB_STAGE/usr/share/applications/tetherust.desktop"
  cp assets/tetherust.svg "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps/tetherust.svg"
  if [ -f assets/tetherust.png ]; then
    cp assets/tetherust.png "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps/tetherust.png"
  fi

  INSTALLED_SIZE="$(du -sk "$DEB_STAGE/usr" | cut -f1)"
  cat > "$DEB_STAGE/DEBIAN/control" <<EOF
Package: tetherust
Version: ${VERSION}
Section: net
Priority: optional
Architecture: ${ARCH_DEB}
Installed-Size: ${INSTALLED_SIZE}
Depends: wget
Maintainer: maximofraisinet <maximofraisinet1@gmail.com>
Description: Resilient wget-backed download manager
 Desktop download manager written in Rust using wget -c for automatic
 resume and retries on unstable connections, with serial/parallel queue
 ordering and per-download logs.
EOF

  cat > "$DEB_STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
exit 0
EOF

  cat > "$DEB_STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
  gtk-update-icon-cache -f -t /usr/share/icons/hicolor >/dev/null 2>&1 || true
fi
if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database /usr/share/applications >/dev/null 2>&1 || true
fi
exit 0
EOF

  chmod 755 "$DEB_STAGE" "$DEB_STAGE/DEBIAN" "$DEB_STAGE/DEBIAN/postinst" "$DEB_STAGE/DEBIAN/postrm" \
    "$DEB_STAGE/usr" "$DEB_STAGE/usr/bin" \
    "$DEB_STAGE/usr/share" "$DEB_STAGE/usr/share/applications" \
    "$DEB_STAGE/usr/share/icons" "$DEB_STAGE/usr/share/icons/hicolor" \
    "$DEB_STAGE/usr/share/icons/hicolor/scalable" "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps" \
    "$DEB_STAGE/usr/share/icons/hicolor/256x256" "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps"
  chmod 644 "$DEB_STAGE/DEBIAN/control" \
    "$DEB_STAGE/usr/share/applications/tetherust.desktop" \
    "$DEB_STAGE/usr/share/icons/hicolor/scalable/apps/tetherust.svg"
  if [ -f "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps/tetherust.png" ]; then
    chmod 644 "$DEB_STAGE/usr/share/icons/hicolor/256x256/apps/tetherust.png"
  fi

  dpkg-deb --root-owner-group --build "$DEB_STAGE" "$DIST_DIR/tetherust_${VERSION}_${ARCH_DEB}.deb" >/dev/null
  echo "Built: dist/tetherust_${VERSION}_${ARCH_DEB}.deb"
else
  echo "Skipped .deb: dpkg-deb not installed."
fi

# 3. AppImage
APPDIR="$BUILD_DIR/AppDir"
mkdir -p \
  "$APPDIR/usr/bin" \
  "$APPDIR/usr/share/applications" \
  "$APPDIR/usr/share/icons/hicolor/scalable/apps" \
  "$APPDIR/usr/share/icons/hicolor/256x256/apps"

cp "$BIN_PATH" "$APPDIR/usr/bin/tetherust"
chmod 755 "$APPDIR/usr/bin/tetherust"
cp assets/tetherust.desktop "$APPDIR/tetherust.desktop"
cp assets/tetherust.desktop "$APPDIR/usr/share/applications/tetherust.desktop"
cp assets/tetherust.svg "$APPDIR/tetherust.svg"
cp assets/tetherust.svg "$APPDIR/usr/share/icons/hicolor/scalable/apps/tetherust.svg"
if [ -f assets/tetherust.png ]; then
  cp assets/tetherust.png "$APPDIR/tetherust.png"
  cp assets/tetherust.png "$APPDIR/usr/share/icons/hicolor/256x256/apps/tetherust.png"
fi

cat > "$APPDIR/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/tetherust" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

APPIMAGETOOL=""
if command -v appimagetool >/dev/null 2>&1; then
  APPIMAGETOOL="$(command -v appimagetool)"
elif [ "$FETCH_APPIMAGETOOL" -eq 1 ]; then
  APPIMAGETOOL="$BUILD_DIR/appimagetool"
  curl -fsSL "https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH_APP}.AppImage" -o "$APPIMAGETOOL"
  chmod +x "$APPIMAGETOOL"
fi

if [ -n "$APPIMAGETOOL" ]; then
  ARCH="$ARCH_APP" "$APPIMAGETOOL" --appimage-extract-and-run "$APPDIR" "$DIST_DIR/tetherust-${VERSION}-${ARCH_APP}.AppImage"
  echo "Built: dist/tetherust-${VERSION}-${ARCH_APP}.AppImage"
else
  echo "Skipped .AppImage: appimagetool not found (run with --fetch-appimagetool or build via GitHub Actions)."
fi
