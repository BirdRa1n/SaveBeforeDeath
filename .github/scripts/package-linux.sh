#!/usr/bin/env bash
# Gera os pacotes do Linux com o nsh e junta os arquivos da release em dist/.
#
# Usado pelo CI (ci.yml) e pela release (release.yml). Precisa do `nsh` no PATH, do
# GTK 4 de desenvolvimento (libgtk-4-dev) e do `appimagetool` (no PATH ou em NSH_APPIMAGETOOL).
#
# O CLI `sbdeath` vai dentro do .tar.gz, ao lado do executável do app. O AppImage
# continua só com o app (um AppImage não tem como pôr um comando no PATH).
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

# CLI sbdeath (crates/sbdeath).
cargo build --release --locked -p sbdeath

nsh package --target linux --format appimage --icon assets/icon.png --app-version "$version"

tarball="$pkg/$name.tar.gz"
appimage="$(find "$pkg" -maxdepth 1 -name "$name*.AppImage" | head -n 1)"
[ -f "$tarball" ] || { echo "nsh package não gerou $tarball" >&2; exit 1; }
[ -n "$appimage" ] || { echo "nsh package não gerou o AppImage" >&2; exit 1; }

# Refaz o .tar.gz com o sbdeath na pasta de cima (a do executável do app).
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
tar -xzf "$tarball" -C "$work"
top="$(find "$work" -mindepth 1 -maxdepth 1 -type d | head -n 1)"
[ -n "$top" ] || { echo "$tarball não tem uma pasta de cima" >&2; exit 1; }
install -m 755 target/release/sbdeath "$top/sbdeath"
tar -czf "$tarball" -C "$work" "$(basename "$top")"

mkdir -p "$out"
cp "$tarball" "$out/$name-$version-linux-$arch.tar.gz"
cp "$appimage" "$out/$name-$version-$arch.AppImage"
chmod +x "$out/$name-$version-$arch.AppImage"
ls -la "$out"
