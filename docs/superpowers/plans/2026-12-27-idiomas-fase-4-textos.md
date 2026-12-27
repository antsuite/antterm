# Idiomas, fase 4: textos de fuera de la app

Los que ve quien descarga o configura antTerm. El español es el de hoy, salvo lo marcado con ◆. El README se traduce al construir, con el glosario del final.

## Configuración de ejemplo

Versión de Mac. Solo se listan los comentarios que se traducen: las opciones y las líneas que solo enumeran valores (`cursor-style`, `macos-option-as-alt`) no cambian.

```text
# antTerm configuration. Format: key = value. An empty value restores the default.
# Reload with ⌘⇧, (antTerm ▸ Reload configuration).

# App language: auto, es, or en. With auto, the system’s. Takes effect after a restart.

# Themes: ant-dark, ant-light, ant-contrast. Also: light:ant-light,dark:ant-dark

# Editor that opens file paths (⌘-click) and errors (⌘E and ⌘⇧E): auto (the first one installed), code, cursor, zed,
# subl, idea, nvim, vim… or a command with {file}, {line}, and {column}. Terminal editors open in a pane.

# Command cards: each command with its output, its result, and buttons to copy or repeat it. ⌘↑ and ⌘↓ move between them;
# where there are no cards, those keys go to the program.
# With zsh, bash 4.4 or later (not the one in macOS), or fish 4, without `command` and, in zsh and bash, without a DEBUG trap. With false, the classic view.

# tab-position: where the tab bar goes: top, left, or right. You can also change it from the menu, which saves your choice here.
# Initial width of the vertical bar, from 120 to 400
# tab-groups: how tabs are grouped. manual: in the groups you make. repository: automatically, by the Git repository
# they are in. You can also change it from the menu; groups made by hand are kept.

# History: saves closed tabs with their contents, unencrypted and readable only by you, so you can reopen them.
# With false, it stops saving and deletes what was saved from open tabs.
# Days to keep them (1 to 365) and MB they can take up in total (10 to 10000)

# Notifications: from the system, plus a mark on the tab, when a long command you aren’t watching finishes.
# They need the cards (command-cards) and a compatible shell.
# Seconds after which a command counts as long (1 to 86400)
# The ones programs ask for (OSC 9 and OSC 777)

# git-panel: auto (appears when you enter a repository) or hidden (only with ⌘⌥G)
# Look up the current branch’s PR on GitHub using gh
```

En Linux cambia lo mismo que en español: «Reload with Ctrl+Shift+, (menu ▸ Reload configuration)», «(Ctrl+click)», «(Ctrl+Shift+J and Ctrl+Alt+J)», «Ctrl+Shift+↑ and ↓», «Ctrl+Shift+G», y sin «(not the one in macOS)».

## Web

| Español | Inglés |
|---|---|
| antTerm: cada comando, en su tarjeta | antTerm: every command in its own card |
| Terminal nativa para macOS y Linux con panel Git, pestañas por proyecto y errores que se abren en tu editor. Versión preliminar, libre y gratuita. | A native terminal for macOS and Linux with a Git panel, tabs by project, and errors that open in your editor. Free and open source preview. |
| Terminal nativa para macOS y Linux. Pruébala y cuéntanos qué falla. | A native terminal for macOS and Linux. Try it and tell us what breaks. |
| Saltar al contenido | Skip to content |
| Principal · Instalar · Qué probar · Código | Main · Install · What to try · Code |
| ◆ English (enlace en la barra) | Español |
| Una hormiga asomada tras el símbolo de un terminal | An ant peeking out from behind a terminal prompt |
| Cada comando, en su tarjeta | Every command in its own card |
| antTerm es una terminal nativa para macOS y Linux. Separa cada comando de su salida, te enseña el repositorio al lado y abre los errores en tu editor. | antTerm is a native terminal for macOS and Linux. It gives each command and its output a card, shows your repository alongside, and opens errors in your editor. |
| Descargar · Versión preliminar | Download · Preview version |
| Mac con Apple Silicon: M1 o posterior | Mac with Apple silicon: M1 or later |
| Mac con Intel: macOS 14 o posterior | Mac with Intel: macOS 14 or later |
| Linux x86_64: Intel o AMD, 64 bits | Linux x86_64: Intel or AMD, 64-bit |
| Linux ARM: 64 bits | Linux ARM: 64-bit |
| ◆ En español y en inglés. Libre y gratuita, con licencia Apache 2.0. Al abrirla por primera vez, macOS te pedirá un paso más. | In English and Spanish. Free and open source under the Apache 2.0 license. The first time you open it, macOS will ask for one more step. |
| Ventana de antTerm: a la izquierda, pestañas agrupadas por proyecto; en el centro, comandos en tarjetas, una con un error de compilación; a la derecha, el grafo de ramas de Git. | antTerm window: on the left, tabs grouped by project; in the middle, commands in cards, one with a compile error; on the right, the Git branch graph. |
| Sabes qué falló sin buscarlo | See what failed without looking for it |
| Cada tarjeta dice en qué carpeta y rama se ejecutó, cómo terminó y cuánto tardó. Las que fallan llevan el borde rojo. | Each card shows the folder and branch it ran in, how it ended, and how long it took. Failed ones get a red border. |
| Con ⌘ y un clic en `carrito.swift:4:44` se abre esa línea en tu editor. ⌘E recorre todos los errores sin tocar el ratón. | ⌘-click `cart.swift:4:42` to open that line in your editor. ⌘E steps through every error without touching the mouse. |
| Tu shell es el de siempre, con tu prompt, tus alias y tus plugins. Las tarjetas funcionan con zsh, bash 4.4 y fish 4. | It’s still your shell, with your prompt, aliases, and plugins. Cards work with zsh, bash 4.4, and fish 4. |
| Tres tarjetas de comandos; la segunda, en rojo, muestra «Error 1, 1 ubicación, 0,1 s». | Three command cards; the second, in red, shows “Error 1, 1 location, 0.1 s”. |
| El repositorio, a la vista | Your repository, in view |
| Al entrar en un proyecto aparece su panel: de qué rama sales, cuánto te has separado de ella y qué has cambiado. | Enter a project and its panel appears: which branch you started from, how far you’ve moved from it, and what you’ve changed. |
| Desde ahí preparas archivos, haces commits, llevas commits de una rama a otra, subes y abres la PR. Usa el `git` que ya tienes y, para las PR, `gh`. | From there you stage files, commit, move commits between branches, push, and open the PR. It uses the `git` you already have and, for PRs, `gh`. |
| Panel Git con la rama actual, de dónde sale, y el grafo de todas las ramas. | Git panel with the current branch, where it comes from, and the graph of all branches. |
| Y lo que se agradece a diario | And the everyday things |
| Pestañas por proyecto. Se agrupan a mano o solas, por repositorio. Cada una enseña su rama. | Tabs by project. Group them by hand or automatically, by repository. Each one shows its branch. |
| Reabrir lo cerrado. Las pestañas vuelven con lo que se veía en ellas, hasta un mes después. | Reopen what you closed. Tabs come back with what was on screen, up to a month later. |
| Avisos. Te avisa cuando acaba un comando largo que no estabas mirando. | Notifications. Know when a long command you weren’t watching finishes. |
| Tareas del proyecto. Busca y lanza las tareas que tu proyecto ya define. | Project tasks. Find and run the tasks your project already defines. |
| Divisiones. Varios paneles en una pestaña, ampliables y redimensionables. | Splits. Several panes in one tab, which you can zoom and resize. |
| Lo de siempre, bien. vim, tmux, ratón, color de 24 bits, emoji e hipervínculos. | The basics, done well. vim, tmux, mouse, 24-bit color, emoji, and hyperlinks. |
| Instalar · En Mac · En Linux | Install · On Mac · On Linux |
| Descomprime el archivo y lleva antTerm a Aplicaciones. | Unzip the file and move antTerm to Applications. |
| Ábrela. macOS dirá que no puede comprobarla: cierra el aviso sin moverla a la papelera. | Open it. macOS will say it can’t verify it: close the message without moving the app to the Trash. |
| Ve a Ajustes del Sistema ▸ Privacidad y seguridad, baja hasta Seguridad y pulsa **Abrir igualmente**. | Go to System Settings ▸ Privacy & Security, scroll down to Security, and click **Open Anyway**. |
| Solo pasa la primera vez. Apple cobra una cuota anual por certificar las apps, y esta aún no lo está. Si prefieres no saltarte el aviso, puedes compilarla tú. | This only happens the first time. Apple charges a yearly fee to certify apps, and this one isn’t certified yet. If you’d rather not bypass the warning, you can build it yourself. |
| Necesitas GTK 4.12 y glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40 o posteriores. | You need GTK 4.12 and glibc 2.39: Ubuntu 24.04, Debian 13, Fedora 40, or later. |
| Descomprime e instala. No pide permisos de administrador. | Extract and install. No administrator rights needed. |
| Para quitarla, `./instalar.sh --quitar`. En NixOS hay un paquete. | To remove it, `./instalar.sh --uninstall`. There’s a package for NixOS. |
| Las sumas SHA-256 de cada archivo están junto a las descargas, en `SUMAS-SHA256.txt`. | SHA-256 checksums for each file are next to the downloads, in `SUMAS-SHA256.txt`. |
| Qué nos ayuda que pruebes | What to try |
| Lo mejor es usarla para tu trabajo de un día normal. Además, esto todavía no lo hemos comprobado: | The most helpful thing is to use it for a normal day’s work. We also haven’t checked these yet: |
| **Tu prompt.** Powerlevel10k, Starship, direnv, zoxide o atuin. | **Your prompt.** Powerlevel10k, Starship, direnv, zoxide, or atuin. |
| **Linux en un equipo real.** GNOME, KDE, X11 y tarjetas gráficas; hasta ahora solo lo hemos visto en contenedores. | **Linux on a real computer.** GNOME, KDE, X11, and graphics cards; so far we’ve only seen it in containers. |
| **Mac con Intel y Linux x86_64.** Se ha desarrollado en ARM. | **Mac with Intel and Linux x86_64.** It was developed on ARM. |
| **Escritura en Linux con IBus o Fcitx,** y texto en chino o japonés. | **Typing on Linux with IBus or Fcitx,** and text in Chinese or Japanese. |
| Antes de empezar | Before you start |
| Es una versión preliminar: no la uses donde perder una sesión sea un problema. Para poder reabrir pestañas, guarda en tu equipo lo que sale en pantalla, **sin cifrar** y legible solo por tu usuario. Si no lo quieres, pon `tab-history = false` en la configuración. | This is a preview: don’t use it where losing a session would be a problem. So that you can reopen tabs, it saves what appears on screen to your computer, **unencrypted** and readable only by your user. If you don’t want that, set `tab-history = false` in the configuration. |
| Informar de un fallo · Proponer una idea | Report a bug · Suggest an idea |
| Hace falta una cuenta de GitHub, y lo que escribas será público. | You need a GitHub account, and what you write will be public. |
| Código con licencia Apache 2.0; el nombre y el icono, reservados. | Code under the Apache 2.0 license; name and icon reserved. |
| Esta página no usa cookies ni analítica. Consulta a GitHub cuál es la última versión. | This page uses no cookies or analytics. It asks GitHub for the latest version. |
| (script) Todavía no hay ninguna versión publicada · `, preliminar` | No version has been published yet · `, preview` |

## Notas de versión

Un solo archivo, primero en inglés y debajo el texto español de hoy, separados por una línea y con un enlace «Español» arriba.

```markdown
[Español](#español)

Preview version. [How to install it and what to try](https://juandevelop85.github.io/antterm/en/).

| Your computer | File |
|---|---|
| Mac with Apple silicon (M1 or later) | `macos-arm64.zip` |
| Mac with Intel | `macos-x86_64.zip` |
| 64-bit Linux (Intel or AMD) | `linux-x86_64.tar.gz` |
| 64-bit ARM Linux | `linux-arm64.tar.gz` |

**macOS 14 or later.** The app isn’t notarized by Apple, so it won’t open the first time. After trying, go to System Settings ▸ Privacy & Security and click “Open Anyway”.

**Linux.** It needs GTK 4.12 and glibc 2.39 or later: Ubuntu 24.04, Debian 13, or Fedora 40 onward. Extract it and run `./instalar.sh`.

If something fails, [tell us here](https://github.com/juandevelop85/antterm/issues/new?template=bug.yml).
```

GitHub no siempre crea anclas en las notas de una versión: si `#español` no funciona en la vista previa, la primera línea pasa a «Español más abajo.»

## Formularios de GitHub

`bug.yml`, título `[Bug] `:

| Español | Inglés |
|---|---|
| Informar de un fallo | Report a bug |
| Algo no funciona, se ve mal o te ha estorbado | Something doesn’t work, looks wrong, or got in your way |
| Gracias por probar antTerm. Este informe es **público**: antes de pegar texto o capturas, comprueba que no salgan claves, nombres de clientes ni rutas privadas. | Thanks for trying antTerm. This report is **public**: before pasting text or screenshots, check that they don’t show keys, customer names, or private paths. |
| Qué pasó. Qué esperabas y qué ocurrió en su lugar. | What happened. What you expected and what happened instead. |
| Cómo repetirlo. 1. Abro una pestaña en… 2. Ejecuto… | How to reproduce it. 1. I open a tab in… 2. I run… |
| Sistema: macOS con Apple Silicon, macOS con Intel, Linux x86_64, Linux ARM | System: macOS with Apple silicon, macOS with Intel, Linux x86_64, Linux ARM |
| Versión del sistema. En Linux, también el escritorio y si usas Wayland o X11. | System version. On Linux, also your desktop and whether you use Wayland or X11. |
| Versión de antTerm. En Mac, antTerm ▸ Acerca de antTerm. En Linux, `antterm --version`. | antTerm version. On Mac, antTerm ▸ About antTerm. On Linux, `antterm --version`. |
| Shell y tema del prompt. zsh con Powerlevel10k | Shell and prompt theme. zsh with Powerlevel10k |
| Capturas o configuración. Si cambiaste la configuración, pega las líneas que tengan que ver. | Screenshots or configuration. If you changed the configuration, paste the relevant lines. |

`feature.yml`, título `[Idea] `:

| Español | Inglés |
|---|---|
| Proponer una idea | Suggest an idea |
| Algo que echas en falta o que cambiarías | Something you miss or would change |
| Qué intentas hacer. La situación en la que te haría falta, mejor que la solución. | What you’re trying to do. The situation where you’d need it, rather than the solution. |
| Cómo lo resuelves hoy | How you handle it today |

## Avisos legales y descripciones

`NOTICE`, con el inglés primero y el español de hoy debajo:

```text
antTerm
Copyright 2026 Juan Sebastian Vernaza Lopez

The antTerm name and its icon (Resources/antTerm.png, Resources/antTerm.icns, and
rust/linux/data/icons) are not covered by the Apache 2.0 license: see “Licenses”
in README.md.

Includes data derived from the Unicode Character Database, © Unicode, Inc.
Notices for linked libraries are in Resources/AVISOS-TERCEROS.txt.
```

En el español, «ver «Licencias» en README.md» pasa a `README.es.md` ◆.

Introducción de los avisos de terceros, con el inglés primero:

```text
antTerm third-party notices

The macOS app links the libc crate and the Rust standard library. The Linux app also
links the other crates in this list; GTK is provided by the system. Notices for the
standard library are separate, in COPYRIGHT-library.html, next to each binary.
```

El encabezado final pasa a «Width tables · Tablas de anchura: Unicode Character Database» ◆.

| Dónde | Hoy | Queda |
|---|---|---|
| `rust/package.nix` | Terminal con panel Git (GTK 4) | Terminal with a Git panel (GTK 4) |
| `rust/flake.nix` | antTerm — terminal con panel Git | antTerm: terminal with a Git panel |
| `rust/linux/Cargo.toml` | Terminal antTerm para Linux (GTK4) | antTerm terminal for Linux (GTK 4) |

## Capturas en inglés

Mismo montaje que las españolas, con estos nombres:

| Español | Inglés |
|---|---|
| tienda, api | shop, api |
| carrito, servidor, registros, pruebas | cart, server, logs, tests |
| `carrito.swift`, `cupones.swift`, `catalogo.swift`, `precios.swift`, `pruebas.swift`, `LEEME.md` | `cart.swift`, `coupons.swift`, `catalog.swift`, `prices.swift`, `tests.swift`, `README.md` |
| `Linea`, `precio`, `unidades`, `lineas` | `Line`, `price`, `quantity`, `lines` |
| arreglo, feature/carrito | fix, feature/cart |
| Estructura inicial · Catálogo de productos · Corrige redondeo de precios · Prueba del redondeo | Initial structure · Product catalog · Fix price rounding · Test rounding |
| Actualiza dependencias · Fusiona arreglo inicial · Añade carrito · Total con impuestos | Update dependencies · Merge initial fix · Add cart · Total with tax |

## Glosario del README

Los nombres de menús, botones y avisos se copian de `en.txt`, no se traducen de nuevo.

| Español | Inglés |
|---|---|
| tarjeta de comandos · vista clásica | command card · classic view |
| panel (de una división) · panel Git | pane · Git panel |
| pestaña fijada · grupo · marca | pinned tab · group · mark |
| histórico (pestañas cerradas) · historial (líneas) | history · scrollback |
| avisos (del sistema) · avisos (legales) | notifications · notices |
| origen de la rama | base branch |
| motor · prueba de humo | engine · smoke test |
| Intro · Mayús · Papelera | Return en Mac, Enter en Linux · Shift · Trash |
