# Plan de construcción: grupos de pestañas, rama a la vista e iconos

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** agrupar pestañas a mano o por repositorio, ver la rama de cada una y que los iconos de agnoster se dibujen siempre.

**Architecture:** el motor decide el orden, los nombres de los grupos y lee la rama; cada app solo pinta la barra y traduce gestos. Un grupo a mano es un nombre guardado en la pestaña. El modo por repositorio se calcula aparte y nunca lo sobrescribe.

**Tech Stack:** Rust (`rust/core`, `rust/ffi`, `rust/linux` con GTK 4.12), Swift con AppKit y CoreText. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-26-grupos-de-pestanas-design.md`

## Global Constraints

- Rama nueva `feature/grupos-de-pestanas` desde `master`. Los commits los hace el usuario: al acabar se le entrega el mensaje en español.
- Ninguna descarga sin permiso, tampoco de fuentes. No tocar el repositorio de antOS ni los contenedores `redis-db` y `postgres-db`.
- Textos y comentarios en español; claves y acciones en inglés. Lo que no es interfaz va en `rust/core`.
- `write_config` y su lector en Swift cambian a la vez y en el mismo orden; `ant.h` y `rust/ffi`, también.
- `tab-groups` vale `manual` (de serie) o `repository`. Fila vertical de 44 puntos; horizontal, 30 como hoy.
- Las pruebas no tocan la configuración, el estado ni el histórico reales.

## Review Focus

1. **Carpeta en un disco que no responde:** la interfaz no se para y queda la última rama. → tareas 1, 4 y 5.
2. **`cd` que cambia de grupo mientras se arrastra o se renombra:** el gesto termina bien y el cambio se aplica después. → tareas 4 y 5.
3. **Archivo de fijadas antiguo o dañado:** no se pierde ninguna fijada válida. → tarea 1.
4. **Grupo plegado con la pestaña elegida, que se cierra, o cuya última pestaña se cierra:** siempre hay una elegida y visible, y no queda una cabecera vacía. → tareas 4 y 5.
5. **Nombre de grupo hostil o repetido** (tabuladores, muy largo, igual a otro): limpio, unido y bien guardado. → tarea 1.

## Tareas

### Task 1: Motor de grupos y rama

**Files:** Create `rust/core/src/groups.rs`, `rust/core/src/tests/groups.rs`. Modify `tabs.rs`, `history.rs`, `git/head.rs`, `config.rs`, `lib.rs`, `tests/{mod,tabs,history,git}.rs`.

**Interfaces — Produces:**
- `git::head::Place { root: String, branch: Option<String> }`; `git::head::place(dir: &Path) -> Option<Place>`. `root` es el repositorio principal, también desde un worktree. `current` se apoya en ella.
- `groups::Slot { pinned: bool, group: Option<String> }`, donde `group` es la clave: el nombre a mano o la raíz del repositorio.
- `groups::arrange(&[Slot]) -> Vec<usize>`: índices en su orden visible. Es estable.
- `groups::drop_at(&[Slot], from: usize, to: usize, group: Option<&str>) -> Vec<usize>` y `groups::move_group(&[Slot], group: &str, to: usize) -> Vec<usize>`, donde `to` es la posición entre los grupos.
- `groups::labels(roots: &[String]) -> Vec<String>`: nombre de carpeta, o «api · waggi» si se repite.
- `groups::worst(marks: &[Mark]) -> Option<Mark>`.
- `SavedTab::{group: Option<String>, folded: bool}`; `Entry::tab_group: Option<String>`, con la clave `tab_group` en el archivo.
- `Config::tab_groups: String`; acciones `new_tab_group`, `ungroup_tab` y `toggle_tab_group`.

- [ ] **Step 1: Pruebas que fallan**
  - `groups_stay_together`: fijada suelta, suelta, `a`, `b`, `a` fijada → fijada suelta, suelta, `a` fijada, `a`, `b`. Repetir `arrange` no cambia nada.
  - `dropping_changes_group_and_order` y `a_group_moves_whole`.
  - `repeated_names_say_where`: `/x/waggi/api` y `/x/otro/api` → «api · waggi» y «api · otro»; tres niveles iguales, sin repetidos.
  - `worst_mark_wins`: ✗ gana a ●, y ● a ✓.
  - `worktrees_share_their_repository`: worktree → raíz principal y su propia rama; submódulo → la suya; HEAD suelto → 7 caracteres; fuera → `None`.
  - `old_pinned_files_still_load`: líneas de 3 y 4 campos; una dañada entre dos buenas se salta sola. Ida y vuelta con un grupo con tabulador y plegado.
  - `history_remembers_the_group`: ida y vuelta, y una entrada sin `tab_group` se lee.
  - `config_tab_groups`: de serie `manual`; otro valor da error.
- [ ] **Step 2:** `cargo test` desde `rust` → fallan las nuevas.
- [ ] **Step 3: Construir.**
- [ ] **Step 4:** todas las del motor → pasan.

### Task 2: Paso a Swift

**Files:** Create `rust/ffi/src/groups.rs`, `Sources/TerminalCore/Groups.swift`. Modify `rust/ffi/src/{lib,history}.rs`, `Sources/CAnt/ant.h`, `Sources/TerminalCore/{Config,Tabs,History}.swift`, `Tests/TerminalCoreTests/TerminalTests.swift`.

**Interfaces — Produces:** `Groups.{arrange, dropAt, moveGroup, labels, worst}` y `Place(directory:)` con las formas de la tarea 1; `Config.tabGroups`; `SavedTab.group`, `SavedTab.folded` y `HistoryEntry.tabGroup`.

- [ ] **Step 1: Prueba que falla** `groupsCrossTheBridge`: orden, nombres repetidos, un repositorio temporal con worktree, y fijada e histórico de ida y vuelta.
- [ ] **Step 2: Construir.**
- [ ] **Step 3:** `Tools/test.sh` → pasa.

### Task 3: Iconos y fuentes

**Files:** Modify `Sources/antTerm/{FontSet,BoxDrawing,AppDelegate,HistoryWindow}.swift`, `rust/linux/src/{draw,boxes,view,main}.rs`, `SmokeTest.swift`, `rust/linux/src/smoke.rs`. Lo común, en `rust/core/src/config.rs`.

**Interfaces — Produces:** `config::split_weight(family: &str) -> (String, Option<u16>)` («Fira Code Light» → «Fira Code», 300), usada solo si el nombre completo no es una familia instalada; `FontSet.resolve(_ name: String) -> CTFont?` en Mac.

- [ ] **Step 1: Pruebas que fallan**
  - Motor: `weights_are_not_families`, con Thin, ExtraLight, Light, Medium, SemiBold, ExtraBold y Black, separados o juntos («Semi Bold»), y sin tocar «Menlo» ni «Light».
  - Apps: `✘ ⚡ ⚙ ± ✚ ➦ ⇅` y U+E0A0, U+E0B0 y U+E0B2 tienen tinta y no son el cuadro de reserva, con Menlo (Monospace en Linux) y con una fuente inexistente. Esta última genera un aviso.
  - Con una Nerd Font instalada: U+F126 tiene tinta y no sale de su celda.
- [ ] **Step 2: Construir.** U+E0A0 se añade a `BoxDrawing.handles` y a `boxes.rs`. En Mac, los iconos de uso privado que falten se buscan en las Nerd Font instaladas, y se ajustan por su tinta, no por su avance. En Linux, comprobar antes si Pango ya lo hace.
- [ ] **Step 3:** pruebas y captura de un prompt de agnoster en las dos apps.

### Task 4: Barra en Mac

**Files:** Modify `Sources/antTerm/{TabBar,TerminalTab,TerminalWindow,AppDelegate,Recorder,Notifier,SmokeTest}.swift`.

**Interfaces — Produces:** `TerminalTab.{group: String?, place: Place?}`; en `TerminalWindowController`, `setGroup(_:_:)`, `renameGroup(_:to:)`, `ungroup(_:)`, `toggleFold(_:)`, `closeGroup(_:)` y `regroup()`.

- [ ] **Step 1: Comprobaciones que fallan** en la prueba de humo:
  - Crear un grupo desde el menú y nombrarlo; una pestaña nueva nace en él; arrastrar dentro y fuera; mover la cabecera; unir por nombre; deshacer.
  - Plegar: cuenta, marca ✗ de una escondida, la elegida sigue visible, `next_tab` llega a una escondida; cerrar la elegida y la última del grupo.
  - Rama: tras `cd` a un repositorio, tras cambiar HEAD y al salir de él.
  - `repository`: dos pestañas del mismo proyecto se juntan; `cd` cambia de grupo, y no lo hace mientras se renombra; al volver a `manual` regresan los grupos.
  - Una carpeta cuya lectura no termina no bloquea la barra (lectura sustituible en la prueba).
  - Fijada con grupo plegado, al salir y volver; reabrir una pestaña con grupo.
- [ ] **Step 2: Construir.** `regroup()` es el único sitio que reordena.
- [ ] **Step 3:** prueba de humo y capturas a los lados y arriba, en claro y oscuro.

### Task 5: Barra en Linux

**Files:** Modify `rust/linux/src/{tabbar,window,main,recorder,notifier,ui}.rs`, `rust/linux/src/smoke/tabs.rs`, `linux/input-test.py`.

- [ ] **Step 1: Comprobaciones que fallan:** las de la tarea 4. Con teclado y ratón, además, clic en la cabecera, arrastrar una pestaña a un grupo y renombrar el grupo. Las filas pasan de 30 a 44 píxeles: actualizar las posiciones que ya usa esa prueba.
- [ ] **Step 2: Construir,** con las mismas operaciones que en Mac y `gio::spawn_blocking` para leer la rama.
- [ ] **Step 3:** `Tools/test-linux.sh` y capturas a escala 1 y 1,25.

### Task 6: Documentación y comprobación final

- [ ] README: grupos, modos, rama, acciones y fuentes; cifras de pruebas; opción en los dos `config.example`.
- [ ] `Tools/test.sh`, humo de Mac, `Tools/test-linux.sh` y `Tools/test-nix.sh` → todo pasa.
- [ ] Revisión independiente de toda la rama con «Review Focus», y una pasada de correcciones con su prueba.
- [ ] Pedir al usuario que mire su prompt de agnoster y sus proyectos en los dos modos.
