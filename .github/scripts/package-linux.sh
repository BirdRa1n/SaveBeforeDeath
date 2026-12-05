#!/usr/bin/env bash
# Gera os pacotes do Linux com o nsh e junta os arquivos da release em dist/.
#
# Usado pelo CI (ci.yml) e pela release (release.yml). Precisa do `nsh` no PATH, do
# GTK 4 de desenvolvimento (libgtk-4-dev) e do `appimagetool` (no PATH ou em NSH_APPIMAGETOOL).
#
# Uso: ./.github/scripts/package-linux.sh 1.0.0 [dist]
set -euo pipefail

version="${1:?informe a versão, ex.: 1.0.0}"
out="${2:-dist}"
name=SaveBeforeDeath
root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

arch="$(uname -m)"
pkg=.nsh/out

nsh package --target linux --format appimage --icon assets/icon.png --app-version "$version"

tarball="$pkg/$name.tar.gz"
appimage="$(find "$pkg" -maxdepth 1 -name "$name*.AppImage" | head -n 1)"
[ -f "$tarball" ] || { echo "nsh package não gerou $tarball" >&2; exit 1; }
[ -n "$appimage" ] || { echo "nsh package não gerou o AppImage" >&2; exit 1; }

mkdir -p "$out"
cp "$tarball" "$out/$name-$version-linux-$arch.tar.gz"
cp "$appimage" "$out/$name-$version-$arch.AppImage"
chmod +x "$out/$name-$version-$arch.AppImage"
ls -la "$out"
