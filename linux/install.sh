#!/bin/bash
# Compila antTerm y lo instala para el usuario actual. Otro destino: PREFIX=/usr/local linux/install.sh
set -euo pipefail
# El idioma del sistema, con las mismas reglas que la app. Siempre como `$(lang)`: así el cambio de IFS no sale de aquí.
lang() {
  tag=${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}
  case ${tag%%.*} in ''|C|POSIX) echo en; return ;; esac
  set -f; IFS=:
  for t in ${LANGUAGE:-} $tag; do
    case $t in
      [eE][sS]|[eE][sS][_.@-]*) echo es; return ;;
      [eE][nN]|[eE][nN][_.@-]*) echo en; return ;;
    esac
  done
  echo en
}
# Uso: say TEXTO-EN-ESPAÑOL TEXTO-EN-INGLÉS
say() { if [ "$(lang)" = es ]; then echo "$1"; else echo "$2"; fi; }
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
say "Instalado en $prefix/bin/antterm" "Installed in $prefix/bin/antterm"
case ":$PATH:" in *":$prefix/bin:"*) ;; *) say "Añade $prefix/bin a tu PATH para abrirlo por su nombre." "Add $prefix/bin to your PATH to open it by name." ;; esac
