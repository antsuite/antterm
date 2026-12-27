#!/bin/bash
# Compila en modo release y monta build/antTerm.app (firma ad hoc local).
# La app se guarda en ~/Library/Developer/antTerm y build/antTerm.app es un enlace: si el proyecto está en una carpeta
# de iCloud, macOS le pone atributos a cualquier .app que haya dentro y la firma deja de valer.
set -euo pipefail
cd "$(dirname "$0")/.."
source Tools/env.sh
engine
limit 600 swift build "${FLAGS[@]}" -c release --product antTerm
# El icono sale de Resources/antTerm.png (1024 px con transparencia): se rehace si cambia el dibujo.
if [[ ! -f Resources/antTerm.icns || Resources/antTerm.png -nt Resources/antTerm.icns ]]; then
  T=.build/icon/antTerm.iconset; rm -rf $T; mkdir -p $T
  for s in 16 32 128 256 512; do
    sips -z $s $s Resources/antTerm.png --out $T/icon_${s}x$s.png >/dev/null
    sips -z $((s * 2)) $((s * 2)) Resources/antTerm.png --out $T/icon_${s}x$s@2x.png >/dev/null
  done
  iconutil -c icns $T -o Resources/antTerm.icns
fi
# Una carpeta por copia del proyecto.
HOME_APP=$HOME/Library/Developer/antTerm/$(basename "$PWD")-$(pwd -P | cksum | cut -d' ' -f1)
APP=$HOME_APP/nueva/antTerm.app
rm -rf "$APP"; mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp .build/release/antTerm "$APP/Contents/MacOS/"
cp Resources/Info.plist "$APP/Contents/"
cp Resources/antTerm.icns Resources/config{,.es}.example LICENSE NOTICE Resources/AVISOS-TERCEROS.txt "$APP/Contents/Resources/"
# Avisos de la biblioteca estándar de Rust: los de la versión con la que se compiló el motor.
STD=$(PATH="$PATH:$HOME/.cargo/bin" rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html
if [[ -f $STD ]]; then cp "$STD" "$APP/Contents/Resources/"
else echo "Aviso: falta $STD; no distribuyas esta copia sin los avisos de Rust." >&2; fi
xattr -cr "$APP"
codesign --force --sign - "$APP"
codesign --verify --strict "$APP"
# Aparta el paquete anterior en vez de borrarlo: una instancia abierta sigue funcionando.
mkdir -p build
apart() { local old; old=.build/anterior-$(date +%s)-$1; mkdir -p "$old"; mv "$2" "$old/"; }
if [[ -d build/antTerm.app && ! -L build/antTerm.app ]]; then apart build build/antTerm.app; fi
if [[ -d $HOME_APP/antTerm.app ]]; then apart app "$HOME_APP/antTerm.app"; fi
mv "$APP" "$HOME_APP/"
ln -sfn "$HOME_APP/antTerm.app" build/antTerm.app
echo "Listo: build/antTerm.app"
