# Errores con clic: plan

> Se construye en esta sesión con superpowers:executing-plans. Los commits los hace el usuario. Cada tarea: prueba que falla, código, prueba que pasa.

**Objetivo:** ⌘clic o ⌘E llevan de una ruta del terminal a su línea en el editor.
**Diseño:** [2026-12-26-errores-con-clic-design.md](../specs/2026-12-26-errores-con-clic-design.md)
**Arquitectura:** el motor reconoce rutas con el cerrojo del terminal (`places.rs`) y las resuelve sin él, en otro hilo, porque toca el disco. `editor.rs` elige y lanza el editor. Las apps solo pintan, hacen clic y abren el panel de vim.

## Reglas comunes
- Interfaz, comentarios y README en español; claves y acciones en inglés. Sin descargas. Las pruebas no abren tu editor ni tocan tu configuración.
- `write_config` y `Config.swift` cambian juntos, igual que `ant.h` y `rust/ffi`.
- Nada de disco con el cerrojo del terminal ni en el hilo de la interfaz.

## A vigilar en la revisión
1. Disco que no responde al mover el ratón con ⌘: la ventana sigue viva y no se acumulan hilos.
2. Nombres hostiles (`-rf`, `$(x)`, espacios) llegan al editor como un solo argumento con ruta absoluta.
3. ⌘clic en vim o con el ratón capturado no pierde el clic si allí no hay un archivo.
4. Cambiar el ancho o limpiar la pantalla con un error resaltado no resalta otra cosa.
5. Pulsar ⌘E muchas veces seguidas avanza una por pulsación.

## Tarea 1. Reconocer (`rust/core/src/places.rs`, `tests/places.rs`)
- `FilePlace { paths: Vec<String>, line: Option<usize>, column: Option<usize>, span: SearchMatch, directory: Option<String> }`; `paths`, por orden de preferencia.
- `Terminal::place_at(GridPoint) -> Option<FilePlace>`: nada en tarjetas de `ssh` y `mosh`.
- `Terminal::card_places(id) -> Vec<FilePlace>`: solo las que llevan línea, en orden, 2.000 como mucho.
- Pruebas: cada fila de la tabla del diseño, ruta partida en dos filas, horas, direcciones, puntuación, `a/` y `b/` de los diffs, 10.000 líneas en menos de un segundo.

## Tarea 2. Resolver
- `FilePlace::resolve(&self, fallback: Option<&str>) -> Option<PathBuf>`: `~`, absoluta o subiendo hasta la carpeta con `.git`; solo archivos normales.
- `errors(&[FilePlace], fallback) -> Vec<(usize, PathBuf)>`: sin repetidas ni dependencias.
- Al fallar un comando, el hilo de las ramas (`branches.rs`) cuenta sus errores: `Terminal::set_errors(id, n)`, y la cabecera enseña «3 ubicaciones» si cabe.
- `Terminal::error_card(selected: Option<u32>) -> Option<u32>`.

## Tarea 3. Editor (`rust/core/src/editor.rs`, `config.rs`)
- `editor` en la configuración; acciones `next_error` y `previous_error` con sus atajos.
- `editor::open(setting, file, line, column) -> Result<Option<Vec<String>>, String>`: `Some(orden)` si hay que abrir un panel.
- Pruebas con un editor falso que anota sus argumentos.

## Tareas 4 y 5. Mac y Linux
- FFI en `rust/ffi/src/places.rs` y `Sources/TerminalCore/Places.swift`.
- Subrayado bajo el puntero, clic, menú, recorrido con teclado, Intro, Escape y panel para editores de terminal.
- Prueba interna en las dos, y con teclado y ratón reales en Linux.

## Tarea 6. README, `config.example` y todas las pruebas
