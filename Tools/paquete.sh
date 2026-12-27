#!/bin/bash
# Monta el paquete de descarga de este sistema en dist/. En macOS y en Linux.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' rust/Cargo.toml)
arch=$(uname -m); [[ $arch == aarch64 ]] && arch=arm64
out=$PWD/dist; mkdir -p "$out"
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
if [[ $(uname) == Darwin ]]; then
  name=antTerm-$version-macos-$arch
  Tools/build.sh
  # Los atributos que añade el Finder invalidan la firma: se empaqueta una copia sin ellos.
  ditto --norsrc --noextattr --noqtn build/antTerm.app "$T/antTerm.app"
  [[ -f $T/antTerm.app/Contents/Resources/COPYRIGHT-library.html ]] || { echo "Faltan los avisos de la biblioteca estándar de Rust." >&2; exit 1; }
  codesign --verify --strict "$T/antTerm.app"
  rm -f "$out/$name.zip"
  ditto -c -k --norsrc --noextattr --keepParent "$T/antTerm.app" "$out/$name.zip"
  echo "Listo: dist/$name.zip"
else
  name=antTerm-$version-linux-$arch
  PREFIX=$T/$name linux/install.sh
  strip "$T/$name/bin/antterm"
  install -m755 linux/instalar.sh "$T/$name/instalar.sh"
  install -m644 LICENSE NOTICE Resources/AVISOS-TERCEROS.txt "$T/$name/"
  install -m644 rust/linux/data/config.example "$T/$name/config.example"
  install -m644 "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$T/$name/"
  tar -C "$T" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"
  echo "Listo: dist/$name.tar.gz"
fi
