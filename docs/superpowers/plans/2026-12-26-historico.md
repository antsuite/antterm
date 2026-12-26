# Plan de construcción: histórico de pestañas

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** guardar un mes de pestañas cerradas con su contenido y poder verlas, buscarlas y reabrirlas en macOS y Linux.

**Architecture:** el motor en Rust convierte un terminal en texto con códigos de color y al revés, y lleva el almacén en disco. Cada app decide cuándo guardar, en segundo plano, y pone la ventana del histórico. Reabrir es crear un panel cuyo terminal lee el texto guardado antes de que arranque el shell.

**Tech Stack:** Rust (`rust/core`, `rust/ffi`, `rust/linux` con GTK 4.12), Swift 6 con AppKit y SwiftUI. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-26-historico-design.md`

## Global Constraints

- Rama nueva `feature/historico`, desde `feature/pestanas` o desde `master` si ya está integrada.
- Los commits los hace el usuario: al acabar se le entrega el mensaje en español.
- Ninguna descarga sin permiso. No tocar el repositorio de antOS ni los contenedores `redis-db` y `postgres-db`.
- Textos y comentarios en español; claves y acciones en inglés. Lo que no es interfaz va en `rust/core`.
- `write_config` y su lector en Swift cambian a la vez, y en el mismo orden.
- `tab-history` true; `tab-history-days` 30 (1–365); `tab-history-size` 500 MB (10–10000).
- Por panel: 10.000 líneas y 4 MB. Espera: 10 s, o tamaño ÷ 50 KB/s si es mayor.
- Atajos: `cmd+shift+t` y `cmd+y`; en Linux `ctrl+shift+z` y `ctrl+shift+h`. Los actuales no cambian.
- Carpetas 0700 y archivos 0600. Las pruebas no tocan la configuración ni el estado reales.

## Review Focus

1. **Cuelgue o `kill -9`:** al volver a abrir, las pestañas que había están en el histórico. → tareas 2 y 6.
2. **Lo que se borró no queda en disco:** ⌘K, `clear` con historial y «Borrar» eliminan el texto guardado. → tareas 2, 4 y 6.
3. **Contenido hostil:** un archivo guardado con OSC 52, consultas o cambios de modo no copia, no responde al shell ni deja el terminal alterado. → tarea 1.
4. **Salida continua (`yes`, `tail -f`):** no bloquea la interfaz ni escribe más de 50 KB/s de media. → tareas 2 y 4.
5. **Identificadores manipulados** (`../../x` en el archivo de fijadas): nunca se lee ni se borra fuera de la carpeta. → tarea 2.

## Archivos

| Archivo | Responsabilidad |
|---|---|
| `rust/core/src/snapshot.rs`, `tests/snapshot.rs` (nuevos) | Terminal ↔ texto con colores, y tramos para la vista previa |
| `rust/core/src/history.rs`, `tests/history.rs` (nuevos) | Almacén: guardar, listar, buscar, borrar, caducar; fechas en español |
| `rust/core/src/config.rs`, `tabs.rs`, `terminal.rs`, `session.rs` | Claves y acciones; identificador en las fijadas; contador de cambios; si se usó |
| `rust/ffi/src/lib.rs`, `ant.h`, `Sources/TerminalCore/History.swift` (nuevo) | Paso a Swift |
| `Sources/antTerm/Recorder.swift` (nuevo), `TerminalTab.swift`, `TerminalView.swift`, `AppDelegate.swift` | Guardar y reabrir en Mac |
| `Sources/antTerm/HistoryWindow.swift` (nuevo) | Ventana de Mac |
| `rust/linux/src/recorder.rs`, `history.rs` (nuevos), `window.rs`, `view.rs`, `main.rs`, `ui.rs` | Lo mismo en Linux |
| `SmokeTest.swift`, `rust/linux/src/smoke/history.rs` (nuevo), `linux/input-test.py` | Pruebas de las apps |

---

### Task 1: Contenido del terminal como texto

**Files:** Create `rust/core/src/snapshot.rs`, `rust/core/src/tests/snapshot.rs`. Modify `lib.rs`, `terminal.rs`, `parser.rs`, `session.rs`, `tabs.rs` (el comentario de `clean_name` quedó encima de `moved`: devolverlo a su sitio).

**Interfaces — Produces:**

```rust
pub const MAX_LINES: usize = 10_000;
pub const MAX_BYTES: usize = 4 << 20;
pub struct Run { pub text: String, pub fg: u32, pub bg: Option<u32>, pub flags: u16 }   // colores ya resueltos en RGB
impl Terminal {
    pub fn snapshot(&self, max_lines: usize, max_bytes: usize) -> String;
    pub fn restore(&mut self, saved: &str, note: &str);
    pub fn changes(&self) -> u64;        // sube con feed, clear_all, clear_scrollback y full_reset
    pub fn last_command(&self) -> Option<&str>;   // de la última tarjeta ejecutada
}
pub fn runs(saved: &str, colors: &ColorScheme, last_lines: usize) -> Vec<Run>;
// SessionOptions: pub restore: Option<(String, String)>   (texto y nota)
impl Session { pub fn used(&self) -> bool; }   // el usuario envió un retorno de carro; las respuestas del terminal no cuentan
```

`snapshot` recorre siempre la pantalla principal, también con la alternativa activa. Une las filas con salto automático, separa las líneas con `\r\n`, emite solo SGR y OSC 8, y termina en `\x1b[0m`. Quita las filas vacías del final y, si la última tarjeta está en `Writing`, su prompt. Al recortar se queda con las líneas enteras más recientes.

`restore` se llama en `Session::open` **antes** de `enable_cards`, así que lo anterior queda en la tarjeta `Loose` inicial. Después descarta eventos y respuestas, repone modos, márgenes, colores, título y cursor, y deja la nota tenue en su propia línea.

- [ ] **Step 1: Pruebas**

```rust
// Ida y vuelta: negrita, paleta, RGB, subrayado ondulado, enlace, «ñ», 漢字, 👩‍💻, línea más ancha que la pantalla
let s = a.snapshot(MAX_LINES, MAX_BYTES);
let mut b = Terminal::new(80, 24, 1000); b.restore(&s, "Sesión anterior");
assert_eq!(cells(&b)[..n], cells(&a)[..n]);          // texto, colores, atributos y enlaces
assert_eq!(text(&restored_at(40)), text(&a));        // a otro ancho, las mismas líneas lógicas
assert!(alt_open.snapshot(..).contains("debajo") && !alt_open.snapshot(..).contains("en vim"));
assert_eq!(five_lines.snapshot(2, MAX_BYTES).matches("\r\n").count(), 2);   // las dos últimas
assert!(t.snapshot(MAX_LINES, 100).len() <= 100);
// Hostil: OSC 52, CSI c, CSI ?1049h, CSI ?1000h, OSC 0, CSI 3;5r, sin cerrar la última secuencia
t.restore(HOSTILE, "n");
assert!(t.take_events().is_empty() && t.take_responses().is_empty() && !t.is_alt());
assert_eq!((t.modes(), t.title()), (Terminal::new(80, 24, 10).modes(), ""));
// Tras clear_all: snapshot no contiene lo borrado y changes() ha subido
// Sesión real con restore: el shell escribe debajo de la nota y las tarjetas funcionan
```

- [ ] **Step 2:** `Tools/test.sh` falla al compilar.
- [ ] **Step 3: Implementar.**
- [ ] **Step 4:** `ANT_TIMEOUT=200 Tools/test.sh` pasa. Medir `snapshot` con 10.000 líneas de 100 columnas en `--release`: por debajo de 20 ms, porque retiene el terminal.

### Task 2: Almacén, configuración y acciones

**Files:** Create `rust/core/src/history.rs`, `rust/core/src/tests/history.rs`. Modify `lib.rs`, `config.rs`, `tabs.rs`.

**Interfaces — Consumes:** `Run`, `MAX_*` de la tarea 1; `tabs::replace`. **Produces:**

```rust
#[derive(Clone, Debug, PartialEq)]
pub enum Panes { One(usize), Split { axis: Axis, ratio: f64, a: Box<Panes>, b: Box<Panes> } }
#[derive(Clone, Debug, PartialEq)]
pub struct SavedPane { pub directory: Option<String>, pub command: Option<String> }
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String, pub title: String, pub name: Option<String>, pub color: Option<TabColor>, pub pinned: bool,
    pub layout: Panes, pub panes: Vec<SavedPane>,
    pub updated: i64, pub closed: Option<i64>,   // segundos Unix
    pub group: String,                            // lo que se cerró a la vez
    pub by_app: bool,                             // al salir de la app o por un cuelgue
}
pub struct Store { /* carpeta y cerrojo de esta ejecución */ }
impl Store {
    pub fn open(dir: &Path) -> Result<Store, String>;
    pub fn new_id(&self) -> String;                                         // también para `group`
    pub fn save(&self, e: &Entry, texts: &[Option<String>]) -> Result<(), String>;   // None: sin cambios
    pub fn closed(&self) -> Vec<Entry>;                                     // más reciente primero
    pub fn last_group(&self) -> Vec<Entry>;
    pub fn last_session(&self) -> Vec<Entry>;                               // by_app de la ejecución anterior, sin fijadas
    pub fn get(&self, id: &str) -> Option<Entry>;
    pub fn text(&self, id: &str, pane: usize) -> Option<String>;
    pub fn find(&self, id: &str, query: &str) -> Option<String>;            // línea encontrada, sin códigos, hasta 200 caracteres
    pub fn delete(&self, id: &str) -> Result<(), String>;
    pub fn clear(&self) -> Result<(), String>;                              // solo las cerradas
    pub fn prune(&self, now: i64, days: u32, bytes: u64);
}
pub fn history_dir() -> PathBuf;                    // junto a tabs::state_path()
pub fn wait_before_save(bytes: usize) -> Duration;  // max(10 s, bytes / 50 KB/s)
pub fn day_label(t: i64, now: i64) -> String;       // "Hoy", "Ayer", "lunes 21 dic", con año si es otro
pub fn time_label(t: i64) -> String;                // "15:40"
pub fn note(t: i64) -> String;                      // "Sesión anterior · 26 dic 2026, 15:40"
// SavedTab: + pub history: Option<String>.  Config: + tab_history: bool, tab_history_days: u32, tab_history_size: u32 (MB)
```

**En disco:** `history/<id>/<n>.ansi` y `history/<id>/info`, escrito al final. `info` lleva una clave y su valor por línea, escapados como en `tabs`. Los identificadores son hexadecimales con guiones; cualquier otro se rechaza antes de formar una ruta. Cada ejecución mantiene con `flock` un archivo `history/run-<id>`; una entrada sin `closed` cuya ejecución ya no tiene el cerrojo cuenta como cerrada en `updated`, con `by_app` y su ejecución como grupo. El archivo `tabs` admite un cuarto campo opcional con el identificador; las líneas de tres siguen valiendo.

- [ ] **Step 1: Pruebas**

```rust
store.save(&entry, &[Some("hola".into()), None])?;  assert_eq!(store.get(&id), Some(entry));   // divisiones anidadas, nombre con \t
assert_eq!(mode(dir) & 0o777, 0o700);  assert_eq!(mode(info) & 0o777, 0o600);
// Una entrada abierta por otro Store vivo no sale en closed(); al soltarlo sí, con by_app y closed == updated
// Dos entradas del mismo grupo: last_group() devuelve las dos, en su orden de pestaña
// last_session(): solo la ejecución anterior; vacía tras volver a guardar esas entradas desde esta
// find: «NPM TEST» encuentra "np\x1b[31mm te\x1b[0mst"; no encuentra "31m"
// info dañado, truncado o carpeta sin info: closed() devuelve las demás
for bad in ["../x", "/etc", "", "a/b", "."] { assert!(store.get(bad).is_none() && store.delete(bad).is_err()); }
// prune: 31 días → fuera; por tamaño, la más antigua primero; la abierta nunca; un archivo ajeno en la carpeta sigue
// Guardar con menos paneles que antes borra los .ansi que sobran
assert_eq!(wait_before_save(4 << 20).as_secs(), 83);  assert_eq!(wait_before_save(1000).as_secs(), 10);
assert_eq!(load_tabs("red\tapi\t/x\n")[0].history, None);
assert_eq!(Config::parse("tab-history = quizá\ntab-history-days = 0\ntab-history-size = 5").errors.len(), 3);
```

- [ ] **Step 2:** fallan al compilar.
- [ ] **Step 3: Implementar**, con las acciones y atajos de Global Constraints.
- [ ] **Step 4:** `ANT_TIMEOUT=200 Tools/test.sh` pasa.

### Task 3: Paso a Swift

**Files:** Create `Sources/TerminalCore/History.swift`. Modify `rust/ffi/src/lib.rs`, `ant.h`, `Session.swift`, `Terminal.swift`, `Tabs.swift`, `Config.swift`. Test `TerminalTests.swift`.

**Interfaces — Consumes:** tareas 1 y 2. **Produces:** `HistoryEntry`, `SavedPane` y `SavedPanes` como los tipos de Rust; `final class HistoryStore: Sendable` con los mismos métodos; `Session.Options.restore: (text: String, note: String)?`; `Session.used`; `Terminal.changes`, `.snapshot()`, `.lastCommand`; `SavedTab.history`; `Config.tabHistory`, `.tabHistoryDays`, `.tabHistorySize`. `SavedPanes` cruza en preorden: hoja con su índice, o eje, proporción y sus dos ramas.

- [ ] **Step 1: Pruebas:** ida y vuelta de una entrada con divisiones anidadas; `snapshot` y `restore` a través de una `Session` real; valores por defecto de las tres claves.
- [ ] **Step 2:** fallan al compilar. **Step 3:** implementar. **Step 4:** `Tools/test.sh` pasa.

### Task 4: Guardar y reabrir en Mac

**Files:** Create `Sources/antTerm/Recorder.swift`. Modify `TerminalView.swift`, `TerminalTab.swift`, `TerminalWindow.swift`, `AppDelegate.swift`, `SmokeTest.swift`.

**Interfaces — Consumes:** tarea 3. **Produces:**

```swift
@MainActor final class Recorder {
    let store: HistoryStore?                         // nil: desactivado o sin poder abrirse
    func changed(_ t: TerminalTab)                   // programa el guardado
    func flush(_ t: TerminalTab)                     // tras ⌘K: ahora
    func close(_ tabs: [TerminalTab], byApp: Bool)   // síncrono, un solo grupo
    func closePane(_ v: TerminalView, of t: TerminalTab)
}
extension TerminalTab { convenience init(entry: HistoryEntry, store: HistoryStore, config: Config) throws }
// AppDelegate: reopenLast(), reopenSession(), reopen(_ e: HistoryEntry), showHistory()
```

`snapshot` se toma con el terminal retenido; la escritura va a una cola propia en serie. `close` espera a esa cola antes de escribir. `prune` se ejecuta en ella al arrancar y tras cada cierre. Reabrir vuelve a guardar la entrada con `closed = nil`; si algún panel falla, se cierran los creados y la entrada no cambia.

- [ ] **Step 1: Pruebas en la prueba de humo**
  - Cerrar una pestaña con texto en color y `reopen_tab`: vuelven texto, nombre, color, carpeta y la nota; el shell responde; `closed()` queda vacío.
  - Con dos divisiones anidadas: mismo árbol y cada panel con su texto.
  - Cerrar una ventana de tres pestañas: un `reopen_tab` trae las tres, en orden.
  - Una pestaña sin usar no entra. Un panel cerrado aparte sí, como pestaña propia.
  - ⌘K: el texto borrado no aparece en ningún archivo de la carpeta.
  - Guardado automático: con la espera reducida para la prueba, el archivo aparece sin cerrar nada.
  - Con `yes` en marcha 3 s, el hilo principal no se detiene más de 50 ms y hay un guardado como mucho.
  - Fijada: al volver a abrir trae su contenido. `tab-history = false`: no se escribe nada.
  - Aviso de la última vez: aparece con entradas `by_app`; el botón las abre; se va al ejecutar un comando.
- [ ] **Step 2:** fallan. **Step 3:** implementar, con el menú Archivo: «Reabrir pestaña cerrada», «Reabrir las de la última vez», «Histórico…».
- [ ] **Step 4:** `Tools/build.sh` y la prueba de humo pasan; mirar la captura del aviso.

### Task 5: Ventana del histórico en Mac

**Files:** Create `Sources/antTerm/HistoryWindow.swift`. Modify `AppDelegate.swift`, `SmokeTest.swift`.

**Interfaces — Consumes:** tareas 3 y 4. **Produces:** `final class HistoryWindowController: NSWindowController` con un modelo observable: `query`, `days: [(label, [Row])]`, `selected`, `preview`, `reopen()`, `delete()`, `clear()`.

Una sola ventana, en SwiftUI como el panel Git. La búsqueda recorre las entradas en segundo plano, de la más reciente a la más antigua, y añade resultados según llegan; cambiar el texto cancela la anterior. La vista previa usa `runs` con las últimas 2.000 líneas y la letra del terminal. Con varios paneles, uno tras otro separados por su carpeta.

- [ ] **Step 1: Pruebas en la prueba de humo:** agrupa por días; busca por nombre, carpeta y contenido; cambiar el texto descarta resultados viejos; Intro reabre y la fila desaparece; «Borrar» quita la carpeta del disco; «Vaciar» pide confirmación y respeta las abiertas; vacío muestra «Aún no hay pestañas cerradas».
- [ ] **Step 2:** fallan. **Step 3:** implementar. **Step 4:** pasan; mirar capturas con tema oscuro y claro.

### Task 6: Linux

**Files:** Create `rust/linux/src/recorder.rs`, `history.rs`, `smoke/history.rs`. Modify `window.rs`, `view.rs`, `split.rs`, `main.rs`, `ui.rs`, `smoke.rs`, `linux/input-test.py`.

**Interfaces — Consumes:** tareas 1 y 2 directamente. **Produces:** el mismo comportamiento que las tareas 4 y 5, con una ventana GTK. Las escrituras van a un hilo propio por un canal. Cerrar la última ventana termina la app: cuenta como `by_app`.

- [ ] **Step 1: Pruebas:** las mismas de las tareas 4 y 5 en `smoke/history.rs`. En `input-test.py`, un grupo aparte `historico`: escribir, `kill -9` a la app, volver a abrirla y aceptar el aviso; cerrar con Ctrl+Mayús+W y volver con Ctrl+Mayús+Z; abrir con Ctrl+Mayús+H, buscar, Intro, y comprobar que el foco queda en el terminal.
- [ ] **Step 2:** fallan. **Step 3:** implementar. **Step 4:** pasan a escala 1 y 1,25; mirar las capturas.

### Task 7: Documentación y comprobación final

**Files:** Modify `README.md`, `Resources/config.example`, `rust/linux/data/config.example`, `linux/test.sh`, `linux/test-nix.sh`.

- [ ] **Step 1:** sección «Histórico» en el README: uso, atajos, límites, dónde se guarda, que no está cifrado y cómo desactivarlo o vaciarlo. Corregir la limitación de «restauración de sesiones», la de las fijadas y los recuentos de pruebas. Las tres claves en los dos ejemplos.
- [ ] **Step 2:** completas y sin fallos: `ANT_TIMEOUT=200 Tools/test.sh`, prueba de humo de Mac, `Tools/test-linux.sh`, `Tools/test-nix.sh`.
- [ ] **Step 3:** abrir la app de Mac con carpetas de prueba, terminarla con `kill -9`, volver a abrirla y recuperar las pestañas.
- [ ] **Step 4:** revisión independiente de todo el cambio y mensaje de commit para el usuario.
