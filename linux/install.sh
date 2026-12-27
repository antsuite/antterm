#!/bin/bash
# Compila antTerm y lo instala para el usuario actual. Otro destino: PREFIX=/usr/local linux/install.sh
set -euo pipefail
cd "$(dirname "$0")/../rust"
prefix=${PREFIX:-$HOME/.local}
target=${CARGO_TARGET_DIR:-$PWD/target}
cargo build --release --locked -p antterm
install -Dm755 "$target/release/antterm" "$prefix/bin/antterm"
install -Dm644 linux/data/dev.antterm.app.desktop "$prefix/share/applications/dev.antterm.app.desktop"
for s in 48 128 512; do
  install -Dm644 linux/data/icons/$s.png "$prefix/share/icons/hicolor/${s}x$s/apps/dev.antterm.app.png"
done
# El dibujo de versiones anteriores tendría preferencia sobre el nuevo.
rm -f "$prefix/share/icons/hicolor/scalable/apps/dev.antterm.app.svg"
echo "Instalado en $prefix/bin/antterm"
case ":$PATH:" in *":$prefix/bin:"*) ;; *) echo "Añade $prefix/bin a tu PATH para abrirlo por su nombre." ;; esac
