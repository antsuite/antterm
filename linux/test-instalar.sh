#!/bin/bash
# Dentro del contenedor: el idioma de los instaladores y el de la app salen igual, e instalar y quitar funcionan. Uso: test-instalar.sh BINARIO
set -u
src=$(cd "$(dirname "$0")/.." && pwd); app=$1
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
good=0; bad=0
check() { if [ "$2" = "$3" ]; then echo "✓ $1"; good=$((good + 1)); else echo "✗ $1: sale «$2» y se esperaba «$3»"; bad=$((bad + 1)); fi; }
has() { grep -qF -- "$2" <<< "$1" && echo sí || echo no; }

# Un paquete como el que se publica, en una ruta con espacios
P="$T/un paquete"; D="$T/mi destino"; mkdir -p "$P/bin" "$P/share/applications" "$T/casa/.config/antterm"
cp "$app" "$P/bin/antterm"; cp "$src/rust/linux/data/dev.antterm.app.desktop" "$P/share/applications/"
for s in 48 128 512; do mkdir -p "$P/share/icons/hicolor/${s}x$s/apps"; cp "$src/rust/linux/data/icons/$s.png" "$P/share/icons/hicolor/${s}x$s/apps/dev.antterm.app.png"; done
cp "$src/linux/instalar.sh" "$P/"
run() { env -i PATH=/usr/bin:/bin HOME="$T/casa" PREFIX="$D" "$@" 2>&1; }

# Las mismas variables dan el mismo idioma en el instalador y en la app
while IFS='|' read -r expected vars; do
  read -ra v <<< "$vars"
  case $(run ${v[@]+"${v[@]}"} "$P/instalar.sh") in *"Instalado en $D/bin/antterm"*) got=es ;; *"Installed in $D/bin/antterm"*) got=en ;; *) got=nada ;; esac
  check "instalar con «$vars»" "$got" "$expected"
  case $(run ${v[@]+"${v[@]}"} "$app" --help) in *Uso:*) got=es ;; *Usage:*) got=en ;; *) got=nada ;; esac
  check "la app con «$vars»" "$got" "$expected"
done <<'X'
es|LANG=es_CO.UTF-8
es|LANG=es
en|LANG=en_US.UTF-8
en|LANG=de_DE.UTF-8
en|LANG=est_EE
en|
en|LANG=C.UTF-8 LANGUAGE=es
en|LANG=es_ES.UTF-8 LC_ALL=C
en|LANG=es_ES.UTF-8 LC_ALL=en_US.UTF-8
es|LANG=es_ES.UTF-8 LC_ALL=
es|LANG=en_US.UTF-8 LC_MESSAGES=es_ES.UTF-8
en|LANG=es_ES.UTF-8 LANGUAGE=de:en
es|LANG=de_DE.UTF-8 LANGUAGE=de:es
X

# La configuración manda sobre el sistema, y la variable de las pruebas sobre las dos
conf="$T/casa/.config/antterm/config"
echo 'language = es' > "$conf"
check "language = es con el sistema en inglés" "$(has "$(run LANG=en_US.UTF-8 "$app" --help)" Uso:)" sí
check "la variable de las pruebas manda" "$(has "$(run LANG=es_ES.UTF-8 ANTTERM_LANGUAGE=en "$app" --help)" Usage:)" sí
check "los errores de argumentos, en su idioma" "$(has "$(run LANG=en_US.UTF-8 "$app" --nada)" 'opción desconocida: --nada')" sí
echo 'language = en' > "$conf"
check "language = en con el sistema en español" "$(has "$(run LANG=es_ES.UTF-8 "$app" --help)" Usage:)" sí
check "y sus errores" "$(has "$(run LANG=es_ES.UTF-8 "$app" -e)" '-e needs a command')" sí
echo 'language = auto' > "$conf"
check "auto sigue al sistema" "$(has "$(run LANG=es_ES.UTF-8 "$app" --help)" Uso:)" sí

# El archivo de escritorio
desk="$D/share/applications/dev.antterm.app.desktop"
check "Exec con la ruta completa" "$(grep ^Exec= "$desk")" "Exec=\"$D/bin/antterm\""
for l in 'GenericName=Terminal' 'Comment=Terminal with a Git panel' 'Comment[es]=Terminal con panel Git' 'Keywords=shell;console;terminal;git;' 'Keywords[es]=shell;consola;terminal;git;'; do
  check "escritorio: $l" "$(grep -cxF -- "$l" "$desk")" 1
done

# Quitarlo, con cualquiera de las dos opciones
for o in --quitar --uninstall; do
  run LANG=es "$P/instalar.sh" > /dev/null
  check "instalado antes de $o" "$(find "$D" -type f | wc -l)" 5
  check "$o avisa en inglés" "$(run LANG=en "$P/instalar.sh" $o)" "antTerm removed from $D. Your configuration and history are still in place."
  check "$o lo borra todo" "$(find "$D" -type f | wc -l)" 0
  check "$o conserva la configuración" "$(cat "$conf")" 'language = auto'
done
check "en español" "$(run LANG=es "$P/instalar.sh" --quitar)" "antTerm quitado de $D. Tu configuración y tu histórico siguen en su sitio."

# Sin GTK 4 no instala nada y dice por qué
mkdir "$T/falso"; printf '#!/bin/sh\necho "libgtk-4.so.1 => not found"\n' > "$T/falso/ldd"; chmod +x "$T/falso/ldd"
for l in 'es|Falta algo para que antTerm funcione aquí:|Necesita GTK 4.12' 'en|Something antTerm needs is missing here:|It needs GTK 4.12'; do
  IFS='|' read -r id a b <<< "$l"
  out=$(run PATH="$T/falso:/usr/bin:/bin" LANG="$id" "$P/instalar.sh"); code=$?
  check "sin GTK, en $id" "$code $(has "$out" "$a") $(has "$out" "$b") $(has "$out" libgtk-4.so.1) $(find "$D" -type f | wc -l)" "1 sí sí sí 0"
done

# Desde el código, con un `cargo` de mentira: aquí solo importan los mensajes
printf '#!/bin/sh\n' > "$T/falso/cargo"; chmod +x "$T/falso/cargo"; mkdir -p "$T/target/release"; cp "$app" "$T/target/release/antterm"
for l in 'es|Instalado en|a tu PATH para abrirlo' 'en|Installed in|to your PATH to open it'; do
  IFS='|' read -r id a b <<< "$l"
  out=$(run PATH="$T/falso:/usr/bin:/bin" CARGO_TARGET_DIR="$T/target" LANG="$id" "$src/linux/install.sh")
  check "desde el código, en $id" "$(has "$out" "$a $D/bin/antterm") $(has "$out" "$b")" "sí sí"
done
echo "$good correctas, $bad con fallo"; [ $bad = 0 ]
