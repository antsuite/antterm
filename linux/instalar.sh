#!/bin/sh
# Instala antTerm para el usuario actual, sin permisos de administrador.
# Otro destino: PREFIX=/opt/antterm ./instalar.sh     Quitarlo: ./instalar.sh --quitar
# Installs antTerm for the current user, without administrator rights.
# Another folder: PREFIX=/opt/antterm ./instalar.sh     Remove it: ./instalar.sh --uninstall
set -eu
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
cd "$(dirname "$0")"
prefix=${PREFIX:-$HOME/.local}
files="bin/antterm share/applications/dev.antterm.app.desktop"
for s in 48 128 512; do files="$files share/icons/hicolor/${s}x$s/apps/dev.antterm.app.png"; done
if [ "${1:-}" = --quitar ] || [ "${1:-}" = --uninstall ]; then
  for f in $files; do rm -f "$prefix/$f"; done
  say "antTerm quitado de $prefix. Tu configuración y tu histórico siguen en su sitio." \
    "antTerm removed from $prefix. Your configuration and history are still in place."
  exit 0
fi
# Con -r también se ven las funciones que faltan si GTK es demasiado antiguo.
missing=$(LC_ALL=C ldd -r bin/antterm 2>&1 | grep -E 'not found|undefined symbol' | head -n 5 || true)
if [ -n "$missing" ]; then
  say "Falta algo para que antTerm funcione aquí:" "Something antTerm needs is missing here:" >&2; echo "$missing" >&2
  say "Necesita GTK 4.12 o posterior y glibc 2.39 o posterior. En Debian o Ubuntu: sudo apt install libgtk-4-1" \
    "It needs GTK 4.12 or later and glibc 2.39 or later. On Debian or Ubuntu: sudo apt install libgtk-4-1" >&2
  exit 1
fi
for f in $files; do
  mkdir -p "$(dirname "$prefix/$f")"
  cp "$f" "$prefix/$f.nuevo" && mv -f "$prefix/$f.nuevo" "$prefix/$f"
done
# Con la ruta completa, el menú lo encuentra aunque la carpeta no esté en el PATH.
desktop=$prefix/share/applications/dev.antterm.app.desktop
sed "s|^Exec=antterm|Exec=\"$prefix/bin/antterm\"|" "$desktop" > "$desktop.nuevo" && mv -f "$desktop.nuevo" "$desktop"
say "Instalado en $prefix/bin/antterm" "Installed in $prefix/bin/antterm"
command -v git > /dev/null || say "El panel Git necesita git, y no está instalado." "The Git panel needs git, which isn’t installed."
