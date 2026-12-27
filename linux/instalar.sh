#!/bin/sh
# Instala antTerm para el usuario actual, sin permisos de administrador.
# Otro destino: PREFIX=/opt/antterm ./instalar.sh     Quitarlo: ./instalar.sh --quitar
set -eu
cd "$(dirname "$0")"
prefix=${PREFIX:-$HOME/.local}
files="bin/antterm share/applications/dev.antterm.app.desktop"
for s in 48 128 512; do files="$files share/icons/hicolor/${s}x$s/apps/dev.antterm.app.png"; done
if [ "${1:-}" = --quitar ]; then
  for f in $files; do rm -f "$prefix/$f"; done
  echo "antTerm quitado de $prefix. Tu configuración y tu histórico siguen en su sitio."
  exit 0
fi
# Con -r también se ven las funciones que faltan si GTK es demasiado antiguo.
missing=$(LC_ALL=C ldd -r bin/antterm 2>&1 | grep -E 'not found|undefined symbol' | head -n 5 || true)
if [ -n "$missing" ]; then
  echo "Falta algo para que antTerm funcione aquí:" >&2; echo "$missing" >&2
  echo "Necesita GTK 4.12 o posterior y glibc 2.39 o posterior. En Debian o Ubuntu: sudo apt install libgtk-4-1" >&2
  exit 1
fi
for f in $files; do
  mkdir -p "$(dirname "$prefix/$f")"
  cp "$f" "$prefix/$f.nuevo" && mv -f "$prefix/$f.nuevo" "$prefix/$f"
done
# Con la ruta completa, el menú lo encuentra aunque la carpeta no esté en el PATH.
desktop=$prefix/share/applications/dev.antterm.app.desktop
sed "s|^Exec=antterm|Exec=\"$prefix/bin/antterm\"|" "$desktop" > "$desktop.nuevo" && mv -f "$desktop.nuevo" "$desktop"
echo "Instalado en $prefix/bin/antterm"
command -v git > /dev/null || echo "El panel Git necesita git, y no está instalado."
