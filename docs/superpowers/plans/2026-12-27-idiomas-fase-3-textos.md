# Idiomas, fase 3: textos de Linux y de los instaladores

Solo lo que falta. Otras 243 claves del catálogo ya sirven en Linux tal como están. El español es el de hoy, salvo lo marcado con ◆. «↵» es `\n`.

## Aplicación y menús

| Clave | Español | Inglés |
|---|---|---|
| `common.ok` | Aceptar | OK |
| `app.config_not_created` | No se pudo crear la configuración | Couldn’t create the configuration |
| `app.pin_not_opened` | No se pudo abrir una pestaña fijada | Couldn’t open a pinned tab |
| `app.pin_kept` | Sigue guardada para la próxima vez. | It’s still saved for next time. |
| `app.about` | Terminal para desarrollo, de la familia antOs y antFlow. | A terminal for development, from the antOs and antFlow family. |
| `cli.needs_command` | {option} necesita un comando | {option} needs a command |
| `cli.needs_folder` | {option} necesita una carpeta | {option} needs a folder |
| `cli.unknown_option` | opción desconocida: {option} | unknown option: {option} |
| `menu.main` | Menú | Menu |
| `menu.tab` | Pestaña | Tab |
| `menu.tab_bar` | Barra de pestañas | Tab bar |
| `menu.open_config_linux` | Abrir configuración | Open configuration |
| `tabs.toggle_pin` | Fijar o soltar | Pin or unpin |
| `terminal.open_folder` | Abrir carpeta | Open folder |
| `history.list` | Pestañas cerradas | Closed tabs |
| `tasks.list` | Tareas | Tasks |
| `keys.enter` | Intro | Enter |
| `keys.ctrl_enter` | Ctrl+Intro | Ctrl+Enter |

`cli.help_linux`, una línea del catálogo con `\n` y los espacios de alineación:

```text
antTerm, terminal para desarrollo.

Uso: antterm [opciones] [-e comando [argumentos…]]
  -d, --working-directory CARPETA  Carpeta inicial
  -e COMANDO…                      Ejecuta un comando en lugar del shell
      --smoke-test CARPETA         Prueba automática de la interfaz; guarda capturas
      --version                    Muestra la versión
  -h, --help                       Muestra esta ayuda

Configuración: ~/.config/antterm/config (o la variable ANTTERM_CONFIG)
```

```text
antTerm, a terminal for development.

Usage: antterm [options] [-e command [arguments…]]
  -d, --working-directory FOLDER  Starting folder
  -e COMMAND…                     Run a command instead of the shell
      --smoke-test FOLDER         Automatic interface test; saves screenshots
      --version                   Show the version
  -h, --help                      Show this help

Configuration: ~/.config/antterm/config (or the ANTTERM_CONFIG variable)
```

## Panel Git

| Clave | Español | Inglés |
|---|---|---|
| `git.minutes_ago` | hace {count} min | {count} min ago |
| `git.hours_ago` | hace {count} h | {count} h ago |
| `git.days_ago` | hace {count} d | {count} d ago |
| `git.weeks_ago` | hace {count} sem | {count} wk ago |
| `git.months_ago.one` | hace 1 mes | 1 mo ago |
| `git.months_ago.other` | hace {n} meses | {n} mo ago |
| `git.years_ago.one` | hace 1 año | 1 yr ago |
| `git.years_ago.other` | hace {n} años | {n} yr ago |
| `git.popped` | Stash recuperado. | Stash popped. |
| `git.reverted` | Cambios revertidos. | Changes reverted. |
| `git.choose_base` | Elegir origen | Choose base |
| `git.base_label` | Rama de origen | Base branch |
| `git.compare_with` | Comparar con | Compare with |
| `git.shown_commits` | Commits que se muestran | Commits shown |
| `git.changed_files` | Archivos con cambios | Changed files |
| `git.unstage` | Quitar | Unstage |
| `git.stage` | Preparar | Stage |
| `git.resolve` | Marcar como resuelto | Mark as resolved |
| `git.pull_help_linux` | Solo avance rápido; hay más opciones en el menú ⋮ | Fast-forward only; more options in the ⋮ menu |
| `git.graph_help_linux` | Clic: seleccionar · Ctrl+clic: varios · doble clic: ver cambios | Click: select · Ctrl-click: several · double-click: view changes |
| `git.no_repository_hint_linux` | Entra con «cd» en una carpeta con Git y aparecerá aquí. | Use “cd” to enter a folder with Git and it will show up here. |
| `pr.needs_gh_linux` | Para gestionar la PR aquí hace falta GitHub y la herramienta «gh». | Managing the PR here requires GitHub and the “gh” tool. |
| `pr.title_label` | Título de la PR | PR title |

**Dos textos en español que cambian ◆**, porque pasan a usar la clave de Mac:

- «¿Mover «x» a la papelera?» → «… a la Papelera?».
- «Reescribe los 1 commits propios de la rama.» → «Reescribe el commit propio de la rama.»

**No pasan al catálogo:** Commits, Fetch, Pull, Push, Commit, Cherry-pick, los nombres de tipos de letra y de teclas internas, y los símbolos ▾ ✓ ⋮.

## Archivo `.desktop`

| Campo | Sin idioma (inglés) | `[es]` |
|---|---|---|
| `GenericName` | Terminal | Terminal |
| `Comment` | Terminal with a Git panel | Terminal con panel Git |
| `Keywords` | shell;console;terminal;git; | shell;consola;terminal;git; |

## Instaladores

| Español | Inglés |
|---|---|
| antTerm quitado de X. Tu configuración y tu histórico siguen en su sitio. | antTerm removed from X. Your configuration and history are still in place. |
| Falta algo para que antTerm funcione aquí: | Something antTerm needs is missing here: |
| Necesita GTK 4.12 o posterior y glibc 2.39 o posterior. En Debian o Ubuntu: sudo apt install libgtk-4-1 | It needs GTK 4.12 or later and glibc 2.39 or later. On Debian or Ubuntu: sudo apt install libgtk-4-1 |
| Instalado en X | Installed in X |
| El panel Git necesita git, y no está instalado. | The Git panel needs git, which isn’t installed. |
| Añade X a tu PATH para abrirlo por su nombre. | Add X to your PATH to open it by name. |
