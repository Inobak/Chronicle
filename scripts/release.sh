#!/usr/bin/env bash
# Build Chronicle for Windows and Linux on this machine and publish the files as a GitHub
# release, without GitHub Actions.
#
#   scripts/release.sh            # rolling pre-release "nightly" (replaced each time)
#   scripts/release.sh v0.2.0     # versioned release
#
# Needs: rustup + target x86_64-pc-windows-msvc, cargo-xwin, node, gh (logged in).
# Optional: makensis (AUR package "nsis") to also build the Windows installer.
set -euo pipefail
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"

TAG="${1:-nightly}"
SHA="$(git rev-parse --short HEAD)"
OUT="$(mktemp -d)"
trap 'rm -rf "$OUT"' EXIT

# Compilers write source paths into the programs, and with them the name of the home folder.
# CL is read by clang-cl, which builds the C code of the Windows version.
export RUSTFLAGS="--remap-path-prefix=$HOME=/build"
export CFLAGS="-ffile-prefix-map=$HOME=/build" CXXFLAGS="-ffile-prefix-map=$HOME=/build"
export CL="/clang:-ffile-prefix-map=$HOME=/build"

check_paths() {
  [ -f "$1" ] || { echo "$1 is missing" >&2; exit 1; }
  if LC_ALL=C grep -qaF "$HOME" "$1" || LC_ALL=C grep -qaP "$(printf '%s' "$HOME" | sed 's/./&\\x00/g')" "$1"; then
    echo "$1 contains $HOME: run 'cargo clean' in src-tauri and try again" >&2
    exit 1
  fi
}

echo "==> Windows portable exe (cross-compiled with cargo-xwin)"
npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --no-bundle
check_paths src-tauri/target/x86_64-pc-windows-msvc/release/chronicle.exe
cp src-tauri/target/x86_64-pc-windows-msvc/release/chronicle.exe "$OUT/Chronicle-windows-portable.exe"

if command -v makensis >/dev/null; then
  echo "==> Windows installer (NSIS)"
  # When cross-compiling from Linux, Tauri asks makensis for the 32-bit stubs, which are not
  # shipped by the AUR package. Let Tauri generate installer.nsi, then switch it to amd64.
  npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis \
    --config '{"bundle":{"active":true}}' || true
  NSI=src-tauri/target/x86_64-pc-windows-msvc/release/nsis/x64
  sed -i 's/^\xef\xbb\xbfTarget x86-unicode/\xef\xbb\xbfTarget amd64-unicode/; s#Plugins/x86-unicode#Plugins/amd64-unicode#' "$NSI/installer.nsi"
  (cd "$NSI" && makensis -V2 installer.nsi)
  cp "$NSI/nsis-output.exe" "$OUT/Chronicle-windows-setup.exe"
else
  echo "==> makensis not found: skipping the Windows installer"
fi

echo "==> Linux packages (deb, rpm, AppImage)"
NO_STRIP=1 npx tauri build --bundles deb,rpm,appimage --config '{"bundle":{"active":true}}'
check_paths src-tauri/target/release/chronicle
cp src-tauri/target/release/bundle/deb/*.deb src-tauri/target/release/bundle/rpm/*.rpm \
   src-tauri/target/release/bundle/appimage/*.AppImage "$OUT/"

(cd "$OUT" && sha256sum * > SHA256SUMS)
ls -lh "$OUT"

if [ "$TAG" = nightly ]; then
  git fetch -q origin
  git merge-base --is-ancestor HEAD origin/main || { echo "Push HEAD first" >&2; exit 1; }
  gh release delete nightly --cleanup-tag --yes >/dev/null 2>&1 || true
  gh release create nightly "$OUT"/* --prerelease --target "$(git rev-parse HEAD)" \
    --title "Nightly ($SHA)" \
    --notes "Local build of $SHA. Windows: setup installs for the current user, the portable exe runs as is (needs Microsoft Edge WebView2, included in Windows 10 and 11). If Windows shows \"Windows protected your PC\", click More info, then Run anyway: Chronicle is not signed. Linux: AppImage, deb and rpm. Not tested on every platform yet."
else
  gh release create "$TAG" "$OUT"/* --target "$(git rev-parse HEAD)" --title "Chronicle $TAG" --generate-notes
fi
echo "==> Done: $(gh release view "$TAG" --json url -q .url)"
