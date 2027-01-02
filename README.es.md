# antTerm

[English](README.md) · **Español**

Terminal nativa para macOS y Linux. Inicia tu shell real en un PTY e interpreta su salida con un emulador VT propio.

| | macOS | Linux |
|---|---|---|
| Interfaz | AppKit, SwiftUI y Metal | GTK 4 (Wayland o X11) |
| Motor | Rust (`rust/core`) | El mismo |
| Código de la interfaz | `Sources/` | `rust/linux` |

**[Descargar y probar](https://antsuite.github.io/antterm/)** · [Informar de un fallo](https://github.com/antsuite/antterm/issues/new?template=fallo.yml)

Lo que sigue describe la app de macOS; [antTerm en Linux](#antterm-en-linux) recoge lo que cambia. [Ghostty](https://ghostty.org/docs) sirvió de referencia de interfaz y documentación pública; no se ha copiado código suyo.

## Por qué Rust y Swift

- **Motor en Rust:** emulador, PTY, configuración y Git se escriben una sola vez para los dos sistemas. En las mediciones fue, en general, tan rápido o más que el motor anterior en Swift.
- **Interfaz de macOS en Swift:** acceso directo a AppKit, Metal y CoreText, con teclas muertas/IME y menús sin capas intermedias.

## Instalar con Homebrew (macOS 14 o posterior)

El tap de antSuite se aloja en este repositorio. Por ahora distribuye versiones preliminares sin notarizar.

```sh
brew tap antsuite/tap https://github.com/antsuite/antterm.git
brew install --cask antsuite/tap/antterm
```

```sh
brew upgrade --cask antterm
```

## Buscar actualizaciones (en desarrollo)

En el menú de antTerm o en la paleta, elige **Buscar actualizaciones…** (`check_updates`). La consulta manual usa curl y GitHub Pages para comprobar el canal preliminar. No envía el historial ni la versión instalada. Puedes abrir la página de la nueva versión sin cerrar la sesión. En Linux se necesita curl para esta consulta.

[Distribución, canales y preparación de Homebrew](docs/distribucion.md).

Con `update-check = true`, antTerm consulta al iniciar y, mientras esté abierto, como máximo una vez cada 24 horas. Está desactivado por defecto. Los fallos de red son silenciosos en segundo plano. La aplicación no instala nada ni reinicia sesiones.

## Compilar y ejecutar

Requisitos: macOS 14 o posterior, un Mac con Metal y las Command Line Tools con Swift 6 (no hace falta Xcode) y Rust con Cargo (probado con 1.90). La única dependencia externa del motor en Mac es el crate `libc`; si no lo tienes ya, descárgalo una vez:

```bash
cargo fetch --locked --manifest-path rust/ffi/Cargo.toml
```

El resto se compila sin red:

```bash
Tools/build.sh
```

```bash
open build/antTerm.app
```

`build/antTerm.app` es un enlace: la app se guarda en `~/Library/Developer/antTerm`, porque iCloud invalida la firma de las que hay en Documentos o en el Escritorio.

La firma es ad hoc: sirve para este Mac, no para distribuir la app. Los scripts usan `--build-system native` porque el motor predeterminado de SwiftPM 6.4 falló aquí sin Xcode completo; SwiftPM avisa de que esa opción está obsoleta.

## Funciones

- **Terminal:** PTY con shell de inicio de sesión, UTF-8 incremental, 16/256/24 bits de color, estilos SGR (incluidos subrayados ondulados y de color), pantalla alternativa, regiones y márgenes, tabuladores y gráficos DEC.
- **Unicode:** caracteres anchos, acentos combinados, emoji ZWJ, banderas y tonos de piel. Marcos, bloques, braille y Powerline se dibujan a medida.
- **Programas interactivos:** ratón (X10, 1000/1002/1003, SGR, píxeles), pegado delimitado, foco, salida sincronizada, protocolo de teclado Kitty (parcial), hipervínculos OSC 8, colores OSC 4/10/11/12 y copia OSC 52.
- **Historial:** 10 000 líneas por defecto, recomposición al cambiar el ancho y búsqueda.
- **Interfaz:** ventanas, [pestañas](#pestañas) que se agrupan, fijan, colorean y renombran, [histórico](#histórico) para reabrir lo cerrado, [avisos](#avisos) al acabar un comando largo, [rutas de archivo](#errores-con-clic) que se abren en tu editor, divisiones anidadas y redimensionables, ampliar panel, arrastrar archivos, copiar/pegar, selección por palabra, línea o rectángulo (⌥).

### Tarjetas de comandos

Cada comando y su salida forman una tarjeta. Al ejecutarlo, el prompt deja paso a una cabecera con la carpeta, la rama de Git, cómo terminó y cuánto tardó. Los que fallan llevan el borde rojo y el texto «Error N». Se sigue escribiendo en el prompt de tu shell, con tu tema, tu autocompletado, tu historial y tus plugins.

- **Con el ratón:** al pasar por una tarjeta aparecen «Copiar comando», «Copiar salida» y «Repetir». El menú contextual ofrece lo mismo y «Copiar todo».
- **Con el teclado:** ⌘↑ y ⌘↓ seleccionan la tarjeta anterior o la siguiente, y ⌘C copia su salida. Escape, o escribir, quita la selección. En la vista clásica y en los programas a pantalla completa, como vim, ⌘↑ y ⌘↓ llegan al programa.
- **Repetir** solo escribe el comando; tú pulsas Intro. Está disponible con el prompt vacío y sin nada en marcha.

Para volver a la vista clásica, `command-cards = false`. Los paneles abiertos cambian al recargar la configuración; los que se abrieron sin tarjetas siguen sin ellas aunque las actives después.

| Shell | Tarjetas | Probado con |
|---|---|---|
| zsh | Sí | 5.9 en macOS, con oh-my-zsh (agnoster y robbyrussell), y 5.9 de Debian |
| bash 4.4 o posterior | Sí | 5.2 en Linux |
| fish 4 | Sí | 4.0.2 en Linux; sin probar en macOS ni con la 4.1 o posteriores |
| `/bin/bash` de macOS (3.2), fish anterior a la 4 y los demás | No: vista clásica | |

antTerm no modifica tus archivos. Guarda un script propio en su carpeta de caché y arranca con él el shell, que carga tu configuración como siempre: zsh con `ZDOTDIR`, bash con `--posix` y `ENV`, y fish con `--init-command`. Los programas que ejecutes no ven esos ajustes. También hay vista clásica si pones `command` en la configuración o abres un programa concreto.

**Lo que conviene saber**

- SSH, tmux o un shell abierto dentro de otro son una sola tarjeta hasta que terminan.
- `exec zsh` (o `bash`, o `fish`) deja ese panel sin tarjetas. Para volver a cargar tu configuración, usa `source` con su archivo o abre otro panel.
- No se han probado Powerlevel10k, Starship, direnv, zoxide ni atuin. Con un tema que rehaga el prompt a su manera, algún comando puede ir sin tarjeta o verse todo en la vista clásica.
- «Copiar salida» se desactiva si puede faltar parte de ella. «Repetir» y «Copiar comando», si no se sabe con certeza qué se ejecutó.
- En zsh, una trampa `DEBUG` lleva ese panel a la vista clásica, porque saltaría con cada línea de antTerm. Si la pones con la sesión empezada, el cambio llega en el prompt siguiente, y las tarjetas no vuelven hasta abrir otro panel.
- Una línea cancelada con Ctrl+C se oculta, salvo si ocupaba varias líneas.
- Si buscar la rama se queda bloqueado, por ejemplo en un disco de red, las tarjetas siguientes de ese panel no la muestran.

En bash, además:

- «Repetir» y «Copiar comando» necesitan que el comando quede en el historial de bash. No los tienen, por ejemplo, los que empiezan por espacio con `HISTCONTROL=ignorespace` o `ignoreboth`, los que salta `HISTIGNORE` ni varias líneas pegadas de una vez. «Copiar salida» funciona igual.
- Si tus archivos de inicio ponen una trampa `DEBUG`, se usa la vista clásica. Algunas herramientas la instalan sin avisar.
- Con `PROMPT_COMMAND`, lo que este escribe cuenta como salida del comando anterior, y su tiempo, como duración. Si un comando termina sin salto de línea (`printf`, `curl`), su salida no se puede copiar y el siguiente va sin tarjeta.
- Lo de antTerm va al final de `PROMPT_COMMAND`. Si tu configuración comprueba la variable entera, o cómo acaba, antes de añadir algo, lo añadirá otra vez al recargarla.
- Recargar unos archivos que cambian `PS1` y `PROMPT_COMMAND` deja un comando sin tarjeta, o la vista clásica si la variable está exportada o hay una trampa `DEBUG`.
- `read -e` cierra su tarjeta antes de tiempo, y en zsh lo hace `vared`. Con `shopt -u promptvars` se ve texto de antTerm en el prompt.
- Si desactivas el pegado delimitado (`enable-bracketed-paste off`) pueden fallar casos raros: una salida a la que le falta la última línea sin que se avise, o una tarjeta que sigue en marcha tras recargar la configuración.

En fish, además:

- Un comando suspendido con Ctrl+Z figura como terminado, porque fish no lo trata como un error.
- Las tarjetas dependen de las marcas que fish 4 envía por su cuenta al dibujar el prompt. Si una versión no las envía, se usa la vista clásica.
- «Repetir» puede quedar desactivado en un prompt cuya última línea cambia mientras se ve, como los que consultan Git aparte. Vuelve con el primero que no cambie.
- Lo que escriban tus funciones de los eventos `fish_prompt` y `fish_postexec` cuenta como salida del comando anterior.

### Errores con clic

Las rutas de archivo que escriben los compiladores, los linters y las pruebas llevan a su línea en tu editor.

- **Con el ratón:** con ⌘ pulsado, la ruta bajo el puntero se subraya si el archivo existe, y un clic la abre. El menú contextual ofrece «Abrir en el editor», «Copiar ruta» y «Mostrar en Finder».
- **Con el teclado:** ⌘E y ⌘⇧E recorren los errores de la tarjeta seleccionada o, si no hay ninguna, del último comando que falló y los tiene. Intro abre el resaltado; Escape, o escribir, lo deja. Cada línea de código sale una vez, y las de dependencias (`node_modules`, `site-packages`, Cargo, Go) se saltan, aunque se pueden abrir con un clic.
- La cabecera de un comando que falla dice cuántos sitios señala: «Error 1 · 3 ubicaciones».

Reconoce `ruta:42:7`, `ruta:42`, `ruta(42,7)`, `File "ruta", line 42`, los enlaces `file://` y la salida de ESLint, que pone la ruta encima de sus errores. Las rutas relativas se buscan desde la carpeta donde se ejecutó el comando hacia arriba, hasta la raíz del repositorio. Las que llevan espacios, solo entre comillas.

El editor se elige con `editor`:

| Valor | Qué hace |
|---|---|
| `auto` | De serie. El primero instalado: VS Code, Cursor, Zed, Antigravity, Windsurf, Sublime Text, uno de JetBrains, Neovim o Vim |
| `code`, `cursor`, `zed`, `subl`, `idea`, `nvim`, `vim`… | Ese editor |
| `mi-editor +{line} {file}` | Tu orden, con `{file}`, `{line}` y `{column}` |

Los editores de terminal se abren en un panel a la derecha, en la carpeta del comando. No interviene ningún shell: la ruta llega al editor como un solo argumento. Nada se abre sin un clic o Intro, y en las tarjetas de `ssh` y `mosh` no se ofrecen rutas, porque son de otra máquina. El teclado necesita las tarjetas; el ratón funciona también en la vista clásica.

### Pestañas

La barra va arriba, a la izquierda o a la derecha: Visualización ▸ Pestañas, o `tab-position = top | left | right`. Arriba solo aparece si hace falta; en vertical está siempre y su borde se arrastra (`tab-bar-width` es el ancho inicial).

- **Nombre:** doble clic en la pestaña. Intro guarda, Escape cancela y vacío recupera el título automático.
- **Color y fijar:** clic derecho en la pestaña, o el menú Ventana. Los ocho colores salen del tema.
- **Orden:** arrastrando; una línea marca dónde caerá al soltar. Las fijadas van siempre primero; dentro de un grupo, las primeras del grupo.
- **Rama:** en vertical, cada pestaña enseña debajo la rama de Git en la que está su panel activo (o el principio del hash, sin rama) y, fuera de un repositorio, su carpeta. Con la barra arriba, al dejar el ratón encima. Se actualiza al cambiar de carpeta, al acabar un comando y cada tres segundos.

#### Grupos

Hay dos formas de agrupar, y `tab-groups = manual | repository` dice cuál se usa. También se cambia en Visualización ▸ Pestañas (en Linux, en el menú de la ventana), que lo guarda en la configuración.

- **A mano** (`manual`): suelta una pestaña en el centro de otra y quedan juntas en un grupo, con el nombre listo para escribir; si la otra ya tenía grupo, entra en él. También sobre su cabecera, o con clic derecho ▸ «Mover a grupo». Para sacarla, suéltala debajo de todas. Doble clic en la cabecera la renombra; con el nombre de otro grupo, se unen. Una pestaña nueva nace en el grupo de la actual.
- **Por repositorio** (`repository`): cada una va sola al grupo de su repositorio y cambia de grupo al hacer `cd`. Los worktrees van con su repositorio; los submódulos, aparte. Las que no están en ninguno quedan sueltas. Los grupos hechos a mano se conservan para cuando vuelvas a ese modo.

Un clic en la cabecera pliega el grupo: queda el número de pestañas y la [marca](#avisos) más importante de las que esconde. La elegida se ve siempre. Arrastrar la cabecera mueve el grupo entero, y con clic derecho se deshace o se cierran todas sus pestañas.

Sin atajo de fábrica, para `keybind`: `new_tab_group`, `ungroup_tab` y `toggle_tab_group`.

Las fijadas vuelven al abrir antTerm, con su nombre, su color, su grupo, sus divisiones, el contenido que tenían ([histórico](#histórico)) y un shell nuevo en su carpeta. Cerrar la ventana o la app no las olvida; soltarlas, cerrar la pestaña (pide confirmación) o terminar su shell, sí. Si su carpeta no está (un disco sin montar), el shell se abre en `working-directory` o en la personal y se sigue recordando la original hasta que te muevas a otra. Si su shell falla al abrir, sigue guardada. Se guardan en `~/.local/state/antterm/tabs`, o en `$XDG_STATE_HOME/antterm/tabs`.

### Espacios de trabajo

En **Archivo** (macOS) o en el menú principal (Linux), elige **Guardar espacio de trabajo…** y ponle un nombre, por ejemplo `proyecto.antterm`. **Abrir espacio de trabajo…** crea ventanas nuevas sin cerrar las actuales. Puedes guardar varios archivos y actualizar uno al volver a guardarlo. Los cambios posteriores no se guardan automáticamente.

Cada archivo conserva las ventanas y sus pestañas, nombres personalizados, colores, grupos manuales, fijación, divisiones, proporciones, carpetas y la pestaña y el panel activos. Se aplican el tamaño de ventana y el modo de agrupación actuales. Cada panel abre un shell nuevo. Si una carpeta ya no existe, se usa la carpeta de inicio habitual.

Funciona con el histórico desactivado. El archivo contiene rutas y nombres en texto plano. No incluye comandos ni salida y no reanuda procesos. Las pestañas fijadas de la copia también se guardan como fijadas. Límites por archivo: 32 ventanas, 256 paneles y 2 MiB.

### Histórico

Como el de un navegador: las pestañas que cierras, a propósito o por error, se pueden volver a abrir durante un mes con lo que se veía en ellas.

- **Reabrir la última:** ⌘⇧T (Ctrl+Mayús+Z en Linux). Repetido, sigue hacia atrás. Lo que se cerró a la vez, como una ventana entera, vuelve junto.
- **Verlo todo:** ⌘Y (Ctrl+Mayús+H en Linux). Lista por días con vista previa; el buscador mira en nombres, carpetas, comandos y contenido. Intro o doble clic reabre la elegida.
- **Al volver a abrir antTerm,** un aviso ofrece las pestañas de la última vez, también tras un cuelgue. Después sigue en el menú: «Reabrir las de la última vez».

Vuelven el nombre, el color, el grupo, las divisiones y el texto con sus colores; debajo, una línea con la fecha y un shell nuevo en la misma carpeta. No se ejecuta nada: los programas que hubiera en marcha no vuelven, y las tarjetas anteriores se ven como texto normal. Las pestañas en las que no se ejecutó nada no se guardan.

**Privacidad.** El contenido se guarda en `~/.local/state/antterm/history` (o `$XDG_STATE_HOME/antterm/history`), legible solo por tu usuario pero **sin cifrar**: incluye todo lo que salió en pantalla, también claves si las hubo. Limpiar la pantalla (⌘K, Ctrl+Mayús+K en Linux) lo borra también del disco; en la ventana del histórico se borra una pestaña o todas. Con `tab-history = false` no se guarda nada y se borra lo guardado de las pestañas abiertas; las fijadas vuelven entonces sin contenido.

Por panel se guardan las últimas 10.000 líneas, hasta 4 MB, diez segundos después de un cambio (más espaciado si no para de escribir) y al cerrar. Lo cerrado se conserva 30 días y hasta 500 MB: `tab-history-days` y `tab-history-size`.

Elegir la posición en el menú cambia solo esa línea de tu configuración. Si el archivo es de solo lectura, se aplica en esa sesión y te avisa. Las acciones `rename_tab`, `toggle_tab_pin`, `tab_color:red` (o `none`) y `tab_position:left` no tienen atajo; puedes ponérselo:

```ini
keybind = cmd+shift+r=rename_tab
```

### Tareas del proyecto

⌘R (Ctrl+Mayús+R en Linux) enseña lo que se puede lanzar en la carpeta del panel, con un buscador. Intro o doble clic ejecuta la elegida; ⌘Intro (Ctrl+Intro), en otra pestaña. Delante van las últimas que lanzaste: ⌘R e Intro repite la última. Abajo se ve siempre el comando exacto.

| Archivo | Tareas |
|---|---|
| `package.json` | Sus `scripts`, con npm, pnpm, yarn o bun según `packageManager` o el archivo de bloqueo |
| `Makefile` | Objetivos, con el comentario de encima o `## texto` como descripción |
| `justfile` | Recetas públicas |
| `Taskfile.yml` | Tareas que no son internas |
| `Cargo.toml`, `go.mod`, `Package.swift` | Compilar, probar y ejecutar |
| `composer.json` | Sus `scripts` |

- **Carpetas:** la del panel, las de encima hasta la raíz del repositorio y las que cuelgan directamente de ella. El shell no cambia de sitio: se usa la opción de cada herramienta, como `npm --prefix`.
- **Dónde se ejecuta:** en el panel si su prompt está vacío. Si hay un programa en marcha o algo escrito, en una pestaña nueva; también si las [tarjetas](#tarjetas-de-comandos) están apagadas, porque sin ellas no se sabe. (Sin tarjetas, con fish o con un shell antiguo como el bash de macOS, la pestaña se abre pero la tarea no se escribe.)
- **Con parámetros:** una receta de just que los necesita lleva «…» y se escribe sin ejecutar, para completarla.

Abrir la lista solo lee archivos, no ejecuta nada del proyecto. Por eso no salen las tareas que un archivo incluye de otro.

### Avisos

Cuando un comando que tardó 10 segundos o más acaba en una pestaña que no estás mirando, antTerm envía un aviso del sistema («✓ npm test», «Terminó · 2 min 14 s · web · ~/web») y deja una marca en la pestaña: ✓ si fue bien, ✗ si falló, ● si lo pidió un programa. Al pulsar el aviso se abre esa pestaña y ese panel. Al mirar la pestaña, la marca y el aviso se quitan.

Se considera que la miras si es la elegida en la ventana activa, aunque el comando corra en otro panel de la misma pestaña. No se avisa si lo cortas con Ctrl+C. Con una sola pestaña, arriba y sin fijar, nombre ni color, no hay barra ni, por tanto, marca: solo el aviso.

| Opción | De serie | |
|---|---|---|
| `command-notifications` | `true` | Avisar al acabar un comando |
| `command-notifications-after` | `10` | Desde cuántos segundos, de 1 a 86400 |
| `program-notifications` | `true` | Los que piden los programas |

- **Al acabar un comando:** lo dice el shell, así que hace falta lo mismo que para las [tarjetas](#tarjetas-de-comandos): zsh, bash o fish con `command-cards = true`. Dentro de SSH o tmux cuenta la sesión entera. Si un programa a pantalla completa muere sin restaurarla (vim con la conexión SSH caída), el final no se detecta.
- **Pedidos por programas:** con `OSC 9 ; texto` u `OSC 777 ; notify ; título ; texto`, también por SSH. Por ejemplo, `printf '\e]9;Listo\a'`. Uno cada 5 segundos por panel; si llegan más, se enseña el último.
- **Permiso:** macOS lo pide con el primer aviso. Si lo niegas, queda la marca; se cambia en Ajustes ▸ Notificaciones. En Linux, GNOME exige tener instalado el archivo `.desktop` (lo hace `linux/install.sh`).
- **Privacidad:** el aviso enseña el comando y la carpeta, también en la pantalla bloqueada si el sistema lo permite.

### Panel Git

Al entrar con `cd` en un repositorio aparece un panel a la derecha (si la ventana mide al menos 700 puntos). ⌘⌥G lo muestra u oculta; el divisor se puede arrastrar. Se actualiza solo cuando cambian los archivos, también si usas `git` en el terminal.

- **Origen de la rama:** de qué rama sale, en qué commit se bifurcó y cuántos commits lleva cada lado. Git no guarda ese dato: se toma de `gh-merge-base`, del reflog o, si no hay nada mejor, de la rama principal («origen supuesto»). Puedes elegir otra base; la elección dura mientras sigas en ese repositorio.
- **Grafo:** rama actual y su origen, todas las ramas o comparación con otra. Clic selecciona, ⌘clic selecciona varios y doble clic muestra los cambios. Permite cherry-pick (varios, en orden cronológico), revertir y crear ramas; el menú contextual añade más.
- **Cambios:** preparar y quitar archivos, ver diffs, descartar, commit (⌘↩), enmendar, y commit y push. Si hay un conflicto ofrece continuar, omitir o abortar.
- **PR:** estado, revisión y checks de la PR de la rama, y formulario para crearla con [`gh`](https://cli.github.com) y la sesión que ya tengas. Sin `gh`, o en GitLab y Bitbucket, abre la página web de creación.
- **Remoto:** fetch, pull (solo avance rápido; rebase y merge en el menú •••), push y stash.

Fetch, pull, push y la creación de PR solo ocurren si los pides. La única consulta de red automática es leer la PR de la rama en GitHub con `gh` (se desactiva con `git-pull-requests = false`). Push siempre publica en una rama remota del mismo nombre, nunca en otra que figure como upstream. Descartar, revertir, rebase, abortar, deshacer commit, forzar push (con `--force-with-lease`) y crear PR piden confirmación. Los archivos nuevos descartados van a la Papelera.

### Paleta de comandos

Pulsa **⌘⇧P** en macOS o **Ctrl+Mayús+P** en Linux. También puedes elegir **Paleta de comandos…** en Visualización (macOS) o en el menú principal (Linux).

Escribe parte del nombre o su identificador de configuración. Por ejemplo, `pestana` encuentra «Pestaña anterior» y `new_split` muestra las dos formas de dividir el panel. La búsqueda admite abreviaturas e ignora mayúsculas y tildes. Cada acción muestra su atajo si lo tiene.

Usa ↑ y ↓ para elegir, Intro para ejecutar o Esc para cancelar. También puedes pulsar una fila. El texto de búsqueda se queda en la paleta. Para añadir otro atajo, escribe `keybind = f5=command_palette` en la configuración.

### Atajos

| Acción | Atajo |
|---|---|
| Paleta de comandos | ⌘⇧P |
| Ventana / pestaña nueva | ⌘N / ⌘T |
| Dividir a la derecha / abajo | ⌘D / ⌘⇧D |
| Cerrar panel / pestaña / ventana | ⌘W / ⌘⌥W / ⌘⇧W |
| Reabrir pestaña cerrada / histórico | ⌘⇧T / ⌘Y |
| Tareas del proyecto | ⌘R |
| Cambiar de pestaña | ⌃Tab, ⌃⇧Tab, ⌘1…⌘8, ⌘9 (última) |
| Moverse entre paneles | ⌘⌥ flechas |
| Redimensionar / igualar / ampliar panel | ⌘⌃ flechas / ⌘⌃0 / ⌘⇧↩ |
| Copiar / pegar / seleccionar todo | ⌘C / ⌘V / ⌘A |
| Mostrar u ocultar el panel Git | ⌘⌥G |
| Buscar; más antiguo / más reciente | ⌘F; ⌘G / ⌘⇧G |
| Tarjeta anterior / siguiente | ⌘↑ / ⌘↓ |
| Error siguiente / anterior | ⌘E / ⌘⇧E |
| Abrir un enlace o un archivo | ⌘clic |
| Tamaño de letra | ⌘+ / ⌘− / ⌘0 |
| Limpiar pantalla e historial | ⌘K |
| Abrir / recargar configuración | ⌘, / ⌘⇧, |

⇧ al arrastrar selecciona texto aunque el programa use el ratón. ⌘clic abre enlaces.

### Configuración

La app lee `~/.config/antterm/config` (o `$XDG_CONFIG_HOME/antterm/config`). El archivo se crea la primera vez que eliges «Abrir configuración…» o cambias la barra de pestañas desde el menú. El formato es `clave = valor`, con nombres de Ghostty cuando el significado coincide. Se crea en el idioma de la app; el que ya tengas no se toca. Todas las opciones están en [Resources/config.es.example](Resources/config.es.example).

```ini
font-family = Menlo
font-size = 14
theme = light:ant-light,dark:ant-dark
cursor-style = bar
macos-option-as-alt = left
keybind = cmd+ctrl+e=equalize_splits
```

`font-family` admite una familia o una familia con su peso (`Fira Code Light`). Si no está instalada, se usa la del sistema y antTerm avisa al arrancar.

**Idioma.** antTerm sale en español o en inglés, según el idioma del sistema; si no es ninguno de los dos, en inglés. Para elegirlo, `language = es` o `language = en`; se aplica al reiniciar. No cambia el idioma de los programas que ejecutes, y lo que responde Git puede salir en otro.

**Iconos del prompt.** Las flechas y la rama de temas como agnoster las dibuja antTerm, con cualquier fuente. Los demás iconos de Powerlevel10k, Starship y similares salen de cualquier [Nerd Font](https://www.nerdfonts.com) instalada, aunque la del terminal sea otra; si no hay ninguna, se ve un cuadro.

Para usar otro archivo: `open -n build/antTerm.app --args --config /ruta/config`.

## Arquitectura

```
teclado/ratón → TerminalView → Session → PTY → shell
                                  ↑ hilo lector
pantalla ← Metal ← Renderer ← Terminal (estado VT, protegido por un cerrojo)

Session y Terminal son envoltorios de Swift; el PTY, los hilos y el estado viven en Rust.
```

| Ruta | Contenido |
|---|---|
| `rust/core` | Motor: analizador, pantalla, historial, selección, codificación de entrada, sesión, configuración y Git; sin interfaz |
| `rust/ffi`, `Sources/CAnt` | El motor como biblioteca estática con funciones de C, y su cabecera |
| `Sources/AntBridge` | Paso de datos entre Swift y Rust |
| `Sources/TerminalCore` | El terminal, las sesiones y la configuración como tipos de Swift, y el árbol de divisiones; sin AppKit |
| `Sources/GitKit` | Repositorio, PR y grafo como tipos de Swift; sin interfaz |
| `Sources/antTerm` | Ventanas, vista, menús, panel Git (SwiftUI), atlas de glifos (CoreText), render (Metal) y prueba de humo |
| `Sources/antTerm/TerminalView`, `rust/linux/src/view` | Entrada, ratón, portapapeles y búsqueda de cada panel en macOS y Linux |
| `Tools` | Compilación, pruebas y tablas Unicode |
| `Resources` | Icono (`antTerm.png` es el original), `Info.plist` y configuración de ejemplo en los dos idiomas |

La búsqueda se comparte en [el motor](rust/core/src/search.rs). Cada panel guarda las coincidencias de su consulta activa. Con el historial intacto, avanzar o retroceder cambia solo el índice. Al ampliar una consulta con pocas coincidencias se vuelven a explorar las líneas lógicas candidatas, incluidos los saltos automáticos. La salida nueva, el cambio de visibilidad de las tarjetas y el redimensionado actualizan los resultados. La vista agrupa los cambios durante 150 ms para mantener la posición de lectura. Cerrar el buscador libera la caché.

Cada panel tiene un hilo que lee el PTY y actualiza el estado; el hilo principal dibuja, como máximo, una vez por refresco de pantalla. Sin cambios no dibuja, salvo el parpadeo del cursor.

El panel Git ejecuta el `git` instalado en una cola aparte, sin pasar por un shell. Las lecturas automáticas no toman bloqueos ni ejecutan `fsmonitor`, diffs externos o verificadores de firma definidos por el repositorio. La primera acción lee el `PATH` de tu shell de inicio para que los hooks encuentren sus herramientas.

Los comentarios del código y los documentos internos están en español.

## Pruebas

GitHub Actions ejecuta la [CI](.github/workflows/ci.yml) en cada pull request y al subir cambios a `master`. Prueba macOS ARM64 y Linux x86_64, comprueba los avisos de licencias y ejecuta Clippy en el motor. Las diferencias de formato de Rust se adjuntan como referencia y no bloquean la CI. También puedes iniciarla desde Actions → CI → Run workflow.

```bash
Tools/test.sh
```

Primero pasa las 342 pruebas del motor en Rust que corresponden a macOS, tarjetas incluidas, y después 100 en Swift, que lo recorren entero a través de los envoltorios: secuencias VT, Unicode, historial, entrada, configuración, divisiones, entrada aleatoria y Git (repositorios temporales con remotos en disco). Dieciséis de las de Swift ejecutan procesos en PTY reales, entre ellos zsh, vim, Neovim, less, top y curses. La de Neovim se omite si no está en `/opt/homebrew/bin`; la de curses necesita `python3`.

```bash
build/antTerm.app/Contents/MacOS/antTerm --smoke-test /tmp/ant-humo
```

La prueba de humo abre la app real durante unos segundos y hace 589 comprobaciones con eventos de teclado y ratón: comandos, tarjetas, Ctrl+C, copiar/pegar, búsqueda, vim, redimensionado, divisiones, pestañas, histórico, avisos (sin enviarlos), tareas del proyecto y panel Git. La parte de PR usa un `gh` simulado; no se ha creado ninguna PR real. Guarda capturas del render y usa un portapapeles privado. Los eventos son sintéticos: no sustituye a usarla a mano, sobre todo con IME, varios monitores o pantalla completa.

Con `ANTTERM_LANGUAGE=en` hace otro recorrido, más corto: abre menús, pestañas, histórico, tareas y panel Git, y falla si encuentra un texto en español o una clave sin traducir. Los textos de SwiftUI no se pueden leer desde dentro, así que hay que mirar sus capturas.

```bash
ANTTERM_LANGUAGE=en build/antTerm.app/Contents/MacOS/antTerm --smoke-test /tmp/ant-humo-en
```

### Rendimiento del motor

Desde la raíz del repositorio, con Python 3 y Cargo, guarda una referencia antes del cambio y compárala después. Elige un nombre nuevo para cada referencia. Sin opciones se guarda un JSON fechado en `build/bench/`.

```bash
python3 Tools/bench.py --output build/bench/before.json
python3 Tools/bench.py --compare build/bench/before.json
```

La suite optimizada mide la entrada de texto ASCII y ANSI con Unicode, la búsqueda en 10.000 y 100.000 líneas, el reajuste de 100 a 60 columnas y la disposición de 10 tarjetas (1.000 operaciones por muestra). Excluye la preparación de datos, el PTY y el dibujo en pantalla. Tras un calentamiento toma nueve muestras y muestra la mediana y la desviación absoluta mediana (MAD) por operación. Un cambio positivo indica más tiempo. Repite en el mismo equipo, con poca carga y la misma configuración de energía. El informe registra la revisión y si había cambios locales. La comparación exige la misma suite, sistema, CPU y compilador.

Para medir por separado la navegación entre 100.000 coincidencias ya calculadas, ejecuta esta prueba. Informa de la mediana por paso en el motor, sin contar el dibujo ni la comunicación con la interfaz.

```bash
cargo test --locked --release --manifest-path rust/Cargo.toml -p antterm-core cached_navigation -- --ignored --nocapture
```

Última medición de referencia (M3 Pro): `seq 1 400000` en 0,5 s. Preparar un fotograma de 100×60 con 10 tarjetas cuesta 0,026 ms de CPU con líneas cortas, como las de `seq`, y de 0,045 a 0,050 ms con líneas largas, como las de `ls -l`. No se ha comparado con Ghostty.

## Limitaciones frente a Ghostty

Ghostty es mucho más maduro, completo y probado. antTerm no tiene:

- ligaduras ni shaping de texto complejo (árabe, índicos) o bidireccional;
- imágenes (Kitty, Sixel, iTerm2);
- integración con `sudo` y `ssh`, ni mover el cursor del prompt con un clic. Al cambiar el ancho, un prompt largo puede dejar restos;
- plegar tarjetas ni guardarlas al cerrar;
- terminfo propio (usa `TERM=xterm-256color`), terminal rápida desplegable, inspector, AppleScript, entrada segura de teclado ni revivir los programas de una sesión anterior;
- catálogo de temas (solo hay tres), desenfoque de fondo, instalación automática de actualizaciones ni notarización;
- versión para Windows.

Además:

- El protocolo Kitty no informa de pulsaciones de modificadores solos ni distingue el teclado numérico. Los modos rectangulares y la protección de caracteres DEC no están implementados, y no se ha pasado `vttest` ni `esctest`. Todo esto vale también para Linux.
- La anchura de algunos emoji compuestos puede diferir de la que calcula el shell y descolocar la edición de esa línea.
- OSC 52 permite copiar, pero no leer el portapapeles.
- Los atajos con `[` y `]` no son accesibles en algunos teclados, como el español; usa ⌃Tab y ⌘⌥ flechas o reasígnalos.
- El panel Git no prepara fragmentos sueltos de un archivo, no edita conflictos ni hace rebase interactivo, y no gestiona submódulos. Las claves SSH con contraseña deben estar en el agente. Un filtro `clean` definido en `.git/config` sí puede ejecutarse al leer el estado, como con `git status`.
- Las pestañas no se pueden sacar a otra ventana. Con dos copias de la app abiertas a la vez, de las fijadas vale lo último que guarde cualquiera de ellas.
- El panel sigue el directorio del shell, no el de programas o sesiones SSH que ejecutes dentro.
- El árbol de divisiones es lo único del motor que sigue escrito dos veces (Swift y Rust): en cada sistema organiza vistas de su propia interfaz.
- La búsqueda y la recomposición recorren todo el historial: con límites muy altos se notarán.

## antTerm en Linux

Una app GTK 4 sobre el mismo motor: mismas funciones, con las [pestañas](#pestañas), los [avisos](#avisos) y el [histórico](#histórico) (en el menú de la ventana y con clic derecho), las [tarjetas de comandos](#tarjetas-de-comandos), mismo panel Git y el mismo formato de configuración.

### Compilar e instalar

Requisitos: Rust con Cargo (probado con 1.98), GTK 4.12 o posterior con sus archivos de desarrollo, `pkg-config`, un compilador de C y `git`. La primera compilación descarga de crates.io las versiones fijadas en [rust/Cargo.lock](rust/Cargo.lock) (`gtk4`, `libc` y lo que necesitan).

```bash
linux/install.sh
```

Instala el programa, el icono y la entrada del menú en `~/.local`. El paquete de descarga trae `instalar.sh`, que hace lo mismo sin compilar; `./instalar.sh --quitar` lo quita. En Debian los paquetes son `libgtk-4-dev pkg-config git`. En NixOS usa el paquete de abajo.

```bash
antterm --working-directory ~/proyecto
```

`antterm -e programa` abre ese programa en lugar del shell.

### Paquete Nix y antOS

`rust/` es un flake con el paquete `antterm` y un overlay. `flake.lock` fija el mismo nixpkgs que antOS. Para construirlo en Linux:

```bash
nix build path:./rust
```

Para que sea la terminal de antOS, añade antTerm como entrada en su `flake.nix` y selecciónala en la opción que ya existe:

```nix
inputs.antterm = { url = "path:/ruta/a/antterm/rust"; inputs.nixpkgs.follows = "nixpkgs"; };

# en los módulos de la máquina:
nixpkgs.overlays = [ antterm.overlays.default ];
services.antos.desktop.terminal = pkgs.antterm;
```

El nombre `antterm` debe figurar también en los argumentos de `outputs`. Con una ruta local solo se construye en ese equipo; para la ISO o la CI de antOS, antTerm tendrá que estar en un repositorio Git accesible.

### Atajos

| Acción | Atajo |
|---|---|
| Paleta de comandos | Ctrl+Mayús+P |
| Ventana / pestaña nueva | Ctrl+Mayús+N / Ctrl+Mayús+T |
| Dividir a la derecha / abajo | Ctrl+Mayús+O / Ctrl+Mayús+E |
| Cerrar panel / salir | Ctrl+Mayús+W / Ctrl+Mayús+Q |
| Reabrir pestaña cerrada / histórico | Ctrl+Mayús+Z / Ctrl+Mayús+H |
| Tareas del proyecto | Ctrl+Mayús+R |
| Cambiar de pestaña | Ctrl+Tab, Ctrl+Mayús+Tab, Alt+1…Alt+8, Alt+9 (última) |
| Moverse entre paneles | Ctrl+Alt+flechas |
| Redimensionar / igualar / ampliar panel | Ctrl+Alt+Mayús+flechas / Ctrl+Alt+0 / Ctrl+Mayús+Intro |
| Copiar / pegar / seleccionar todo | Ctrl+Mayús+C / Ctrl+Mayús+V / Ctrl+Mayús+A |
| Mostrar u ocultar el panel Git | Ctrl+Mayús+G |
| Buscar | Ctrl+Mayús+F |
| Tarjeta anterior / siguiente | Ctrl+Mayús+↑ / Ctrl+Mayús+↓ |
| Error siguiente / anterior | Ctrl+Mayús+J / Ctrl+Alt+J |
| Abrir un enlace o un archivo | Ctrl+clic |
| Tamaño de letra | Ctrl++ / Ctrl+− / Ctrl+0 |
| Limpiar pantalla e historial | Ctrl+Mayús+K |
| Pantalla completa | F11 |
| Abrir / recargar configuración | Ctrl+, / Ctrl+Mayús+, |

El botón central pega la selección. Mayús al arrastrar selecciona texto aunque el programa use el ratón, y Ctrl+clic abre enlaces. En el panel, Ctrl+Intro crea el commit.

La configuración está en `~/.config/antterm/config`; las opciones, en [rust/linux/data/config.es.example](rust/linux/data/config.es.example). Los textos que pone GTK por su cuenta siguen siempre el idioma del sistema.

### Arquitectura

| Ruta | Contenido |
|---|---|
| `rust/core` | El motor compartido, y las divisiones de la versión de Linux |
| `rust/linux` | Ventanas, vista, panel Git y prueba interna, en GTK 4 |
| `linux`, `Tools/linux.sh` | Instalación y entorno de pruebas en un contenedor |

Cada fila se guarda ya dibujada y solo se rehace si cambia; GTK la compone con la GPU cuando está disponible.

### Pruebas

```bash
Tools/test-linux.sh
```

Necesita Podman. La primera vez crea una imagen a partir de `rust:slim` con paquetes de Debian ([linux/Containerfile](linux/Containerfile)). Ejecuta cinco grupos y guarda capturas en `build/pruebas-linux`:

- **Motor:** 344 pruebas con bash, y después las de integración con el shell otra vez con zsh (39) y con fish (43). La de Neovim se omite si no está instalado, como en ese contenedor.
- **App por dentro:** 693 comprobaciones, a escala 1 y 1,25, de terminal y desplazamiento (con y sin tarjetas), tarjetas de comandos, pestañas, histórico, avisos (sin enviarlos), tareas del proyecto, divisiones y panel Git, con repositorios temporales y un `gh` simulado.
- **Teclado y ratón:** 148 comprobaciones con un teclado, un ratón, un trackpad y un método de entrada virtuales en un escritorio Wayland (sway) sin pantalla.
- **En inglés:** 169 comprobaciones de que ventanas, menús y preguntas salen traducidos y caben.
- **Instaladores:** 51 comprobaciones de instalar, quitar y elegir idioma, con el sistema en varios idiomas.

Para construir el paquete Nix en un contenedor y pasar con el resultado las pruebas de la app por dentro, de teclado y ratón y en inglés (capturas en `build/pruebas-nix`):

```bash
Tools/test-nix.sh
```

Usa el nixpkgs incluido en la imagen `nixos/nix` (GTK 4.24), no el fijado en `flake.lock`.

### Velocidad del motor

Un M3 Pro, la misma entrada y el mismo programa de medida contra el motor actual y el anterior en Swift, ya retirado:

| Prueba | Rust | Swift (retirado) |
|---|---|---|
| Analizar texto sencillo | 315 MB/s | 193 MB/s |
| Analizar color y UTF-8 | 167 MB/s | 51 MB/s |
| `cat` de 12 MB con color, por el PTY | 136 ms | 355 ms |
| `seq 1 400000`, por el PTY | 380 ms | 370 ms |
| Buscar en 10 000 líneas | 2,2 ms | 11,7 ms |
| Leer una pantalla de 200×60 para dibujarla | 6,9 µs | 1,9 µs |

### Límites propios de Linux

- Solo se ha probado en ARM64, dentro de contenedores de Debian 13 y de Nix, con sway y dibujando por software. Faltan por probar x86_64 (el paquete Nix se evalúa, pero no se ha compilado), una GPU real, X11, GNOME, KDE y un NixOS o antOS arrancado.
- No se han probado métodos de entrada como IBus o Fcitx, ni emoji y caracteres chinos o japoneses en pantalla: el contenedor no tiene esas fuentes.
- Los cambios hechos por otros programas en subcarpetas pueden tardar unos 3 segundos en aparecer en el panel, y solo se consultan con la ventana activa.

## Publicar una versión

1. Cambia el número en `rust/Cargo.toml`, `rust/ffi/Cargo.toml` y `Resources/Info.plist`, compila para que se actualicen los `Cargo.lock` y súbelo todo.
2. Sube la etiqueta, con el mismo número:

```bash
git tag v0.4.0 && git push origin v0.4.0
```

GitHub pasa las pruebas, compila para Mac y Linux en Intel y ARM, y publica una versión preliminar con [estas notas](.github/notas-release.md). Si algo falla, no se publica nada. Para ensayarlo sin publicar, lanza a mano el flujo «Versión» desde Actions.

`Tools/paquete.sh` monta en `dist/` el paquete del equipo en el que se ejecuta. La página está en `web/` (en inglés, en `web/en/`) y se publica sola al cambiarla en `master`.

## Licencias

El código de antTerm se publica con la [licencia Apache 2.0](LICENSE): puedes usarlo, modificarlo y distribuirlo, también en productos comerciales, conservando los avisos de [NOTICE](NOTICE). Salvo que digas otra cosa, lo que aportes al proyecto queda con esa misma licencia.

**El nombre y el icono no están incluidos.** Puedes distribuir copias sin modificar con ellos, pero una versión modificada debe llevar otro nombre y otro icono. © 2026 Juan Sebastian Vernaza Lopez, todos los derechos reservados sobre `Resources/antTerm.png`, `Resources/antTerm.icns` y `rust/linux/data/icons`.

**De terceros.** La app de macOS usa frameworks del sistema y las fuentes instaladas, y enlaza la biblioteca estándar de Rust y el crate `libc`. La de Linux usa GTK (LGPL) como biblioteca del sistema y enlaza además otros crates, entre ellos `gtk4`. Las tablas de anchura derivan de la Unicode Character Database (© Unicode, Inc.). Los textos están en [Resources/AVISOS-TERCEROS.txt](Resources/AVISOS-TERCEROS.txt), y los de la biblioteca estándar, en el `COPYRIGHT-library.html` que `Tools/build.sh` copia de tu versión de Rust. Quien distribuya binarios debe incluir ambos junto a `LICENSE` y `NOTICE`.

Si cambian las dependencias, regenera los avisos (con `--check` solo se comprueban):

```bash
Tools/linux.sh python3 /src/Tools/licencias.py > Resources/AVISOS-TERCEROS.txt
```
