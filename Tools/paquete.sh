#!/bin/bash
# Monta el paquete de descarga de este sistema en dist/. En macOS y en Linux.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' rust/Cargo.toml)
arch=$(uname -m); [[ $arch == aarch64 ]] && arch=arm64
out=${ANT_OUT:-$PWD/dist}; mkdir -p "$out"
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
  mkdir "$T/imagen"
  mv "$T/antTerm.app" "$T/imagen/"
  ln -s /Applications "$T/imagen/Applications"
  hdiutil create -quiet -ov -format UDZO -volname antTerm -srcfolder "$T/imagen" "$out/$name.dmg"
  hdiutil verify -quiet "$out/$name.dmg"
  echo "Listo: $out/$name.{zip,dmg}"
else
  name=antTerm-$version-linux-$arch
  PREFIX=$T/$name linux/install.sh
  strip "$T/$name/bin/antterm"
  install -m755 linux/instalar.sh "$T/$name/instalar.sh"
  install -m644 LICENSE NOTICE Resources/AVISOS-TERCEROS.txt "$T/$name/"
  install -m644 rust/linux/data/config{,.es}.example "$T/$name/"
  install -m644 "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$T/$name/"
  tar -C "$T" --owner=0 --group=0 -czf "$out/$name.tar.gz" "$name"
  if command -v dpkg-deb >/dev/null; then
    deb=$T/deb
    doc=$deb/usr/share/doc/antterm
    mkdir -p "$deb/DEBIAN" "$deb/usr"
    cp -R "$T/$name/bin" "$T/$name/share" "$deb/usr/"
    install -Dm644 LICENSE "$doc/copyright"
    install -m644 "$T/$name"/{NOTICE,AVISOS-TERCEROS.txt,COPYRIGHT-library.html,config.example,config.es.example} "$doc/"
    cat > "$deb/DEBIAN/control" <<EOF
Package: antterm
Version: $version
Section: x11
Priority: optional
Architecture: $(dpkg --print-architecture)
Maintainer: antSuite <antsuite@users.noreply.github.com>
Homepage: https://antsuite.github.io/antterm/
Depends: libc6 (>= 2.39), libgcc-s1, libgtk-4-1 (>= 4.12), libglib2.0-0t64, libpango-1.0-0, libgdk-pixbuf-2.0-0, libcairo2, libcairo-gobject2, libgraphene-1.0-0, curl
Recommends: git
Description: Terminal emulator with command cards and Git integration
EOF
    dpkg-deb --root-owner-group --build "$deb" "$out/$name.deb"
  fi
  echo "Listo: $out/$name.tar.gz"
fi
