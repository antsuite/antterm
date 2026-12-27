# Tareas del proyecto: plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans.

**Goal:** listar y lanzar las tareas del proyecto desde una ventana con buscador, en Mac y Linux.
**Architecture:** el motor (Rust) encuentra, ordena y prepara los comandos y sabe cuándo se puede escribir en el shell; cada interfaz solo pinta la lista y decide pestaña.
**Tech Stack:** Rust, SwiftUI/AppKit, GTK4. **Spec:** `docs/superpowers/specs/2026-12-26-tareas-del-proyecto-design.md`

## Global Constraints
- Sin dependencias nuevas ni descargas. Los commits los hace el usuario: cada tarea acaba con pruebas en verde, no con commit.
- Interfaz y comentarios en español; acciones en inglés. ⌘R / Ctrl+Mayús+R = `show_tasks`.
- Leer el disco fuera del hilo de la interfaz. Las pruebas no tocan la configuración ni el estado reales.

## Review Focus
- Nombres hostiles (`; rm`, comillas, saltos): se citan o no se ofrecen → tarea 1.
- FIFO o archivo enorme llamado `Makefile`: no cuelga → tarea 1.
- Shell que pregunta al arrancar: no se le contesta con la tarea → tarea 2.
- Algo a medio escribir en el prompt: no se mezcla → tarea 2.
- La lista llega tarde, cuando ya se cerró o se abrió sobre otra carpeta: se descarta → tareas 3 y 4.

### Task 1: `rust/core/src/tasks.rs` y `tests/tasks.rs`
**Produces:** `struct Task { id, name, detail, source, command: String, needs_args: bool }`; `find(dir: &Path) -> Vec<Task>`; `find_in(dir, home: &Path)`; `matching(&[Task], query: &str, recent: &[String]) -> Vec<usize>`.
- [ ] Pruebas que fallan: cada lector, gestor de Node, carpetas y orden, citado, archivos raros, búsqueda y recientes.
- [ ] Implementar. `cargo test tasks` pasa.

### Task 2: escribir en el shell
**Produces:** `Terminal::prompt_is_empty()`, `Session::run_here(&self, command, run: bool) -> bool`, `Session::run_when_ready(&self, command, run: bool)`; en `ant.h` `ant_session_run_here`, `ant_session_run_when_ready`, `ant_tasks_find`, `ant_tasks_matching`; en Swift `Session.runHere`, `Session.runWhenReady`, `ProjectTask`, `Tasks`.
- [ ] Pruebas en `tests/pty.rs`: prompt vacío ejecuta; a medio escribir o con programa, no; pestaña nueva con y sin tarjetas; pregunta al arrancar no recibe Intro; el usuario se adelanta.
- [ ] Implementar y pasar el motor entero.

### Task 3: Mac — `Sources/antTerm/TasksWindow.swift`, `AppDelegate.swift`, `SmokeTest.swift` (`taskSteps`)
### Task 4: Linux — `rust/linux/src/tasks.rs`, `main.rs`, `window.rs`, `view.rs`, `ui.rs`, `smoke/tasks.rs`, `linux/input-test.py`
En las dos, comprobar: abrir, buscar, orden, Intro en el panel, programa en marcha → pestaña nueva, ⌘/Ctrl+Intro → pestaña nueva, parámetros sin ejecutar, reciente delante, sin tareas, Escape, foco de vuelta.

### Task 5: README, ejemplos de configuración y todas las pruebas
`Tools/test.sh`, compilar y humo en Mac, `Tools/test-linux.sh`, `Tools/test-nix.sh`; después revisión independiente y una sola pasada de correcciones.
