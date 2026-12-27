# Idiomas, fase 1 (motor): plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que todos los textos del motor salgan de un catálogo en español e inglés, y que Swift y Linux puedan pedirle los suyos.

**Architecture:** `lang.rs` decide el idioma una vez, al arrancar; `catalog.rs` lee los catálogos incluidos en el binario y rellena variables y plurales. El motor los usa con la macro `t!`; Swift, con una función `tr` que pasa por el puente C.

**Tech Stack:** Rust (`rust/core`, `rust/ffi`, `rust/linux`), Swift. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-26-idiomas-design.md`. Las fases 2 (Mac), 3 (Linux) y 4 (configuración, web y README) tendrán su propio plan.

## Global Constraints

- Rama `feature/idiomas` desde `master`. Los commits los hace el usuario: cada tarea acaba con pruebas en verde y al final se entrega un mensaje.
- Sin descargas ni dependencias nuevas.
- `language = auto | es | en`; por defecto `auto`. **En esta fase `auto` significa español.**
- Orden: `ANTTERM_LANGUAGE`, `language`, sistema; si nada coincide, inglés.
- Con el idioma en español, ningún texto visible cambia: las pruebas actuales pasan sin tocar sus textos.
- Sin traducir: claves de configuración, acciones, términos y respuestas de Git, y los `panic!` internos.
- Inglés de Estados Unidos, mayúscula solo en la primera palabra, comillas “ ”.
- Las claves se escriben enteras en el código, nunca se construyen.
- `rust/ffi` y `Sources/CAnt/ant.h` cambian a la vez.

## Review Focus

1. **Shell que no arranca:** su mensaje se escribe entre `fork` y `execve`, donde no se puede reservar memoria. El texto se resuelve antes de `fork`. → tarea 4.
2. **Rama, ruta o archivo con llaves** (`{n}`, `{{`): se inserta tal cual, sin volver a interpretarse. → tarea 1.
3. **`language` repetida, entre comillas, vacía o desconocida:** vale la última; vacía o desconocida, `auto`; la desconocida sale como error sin perder las demás opciones. → tarea 2.
4. **Swift pide un texto antes de fijar el idioma:** `TabColor.all` guarda sus etiquetas para siempre. El idioma se fija antes de crear la app. → tarea 5.
5. **Cabecera estrecha en inglés:** los botones no se mueven y el resultado se lee entero. → tarea 4.

## Tareas

### Task 1: Catálogo

**Files:** Create `rust/core/locales/es.txt`, `rust/core/locales/en.txt`, `rust/core/src/catalog.rs`, `rust/core/src/lang.rs` (solo `Lang`, `current` y `with`), `rust/core/src/tests/catalog.rs`. Modify `rust/core/src/lib.rs`, `rust/core/src/tests/mod.rs`, `Tools/env.sh`.

**Interfaces — Produces:**
- `lang::Lang { Es, En }` con `Lang::ALL: [Lang; 2]`, `id(self) -> &'static str` y `parse(tag: &str) -> Option<Lang>`.
- `lang::current() -> Lang`: el fijado; sin fijar, `Es` en esta fase.
- `lang::with<T>(l: Lang, f: impl FnOnce() -> T) -> T`: solo `#[cfg(test)]` y solo en el hilo que llama, para que las pruebas en paralelo no se molesten.
- `catalog::text(key: &'static str) -> &'static str`.
- `catalog::fill(key: &str, vars: &[(&str, &dyn Display)]) -> String`.
- `catalog::parse(source: &str) -> Result<Entries, String>`: el error dice la línea.
- `catalog::render(lang: Lang, active: &Entries, fallback: &Entries, key: &str, vars: &[(&str, &dyn Display)]) -> String`, con `type Entries = HashMap<String, String>`: la parte pura que usan `text` y `fill`, y la que prueban los casos con catálogos inventados.
- `t!("clave")` da `&'static str`; `t!("clave", name = x, n = y)` da `String`. Exportada para `rust/linux`.

- [x] **Step 1: Pruebas que fallan** en `tests/catalog.rs`; las cuatro primeras, con catálogos escritos en la propia prueba:
  - `parses_entries`: comentarios y líneas vacías fuera; `a.b = x = y` da «x = y»; `\n` es un salto; clave repetida, valor vacío o línea sin ` = ` dan error.
  - `fills_by_name`: con «{b} y {a}» el orden lo pone el catálogo; `{{file}}` da «{file}», también en una frase sin variables; el valor `{b}{{` sale igual.
  - `picks_plural`: con `n` 0, 1 y 2, en ambos idiomas, `other`, `one`, `other`.
  - `falls_back`: una clave que solo está en inglés sale en inglés con `Es`; una que no existe devuelve la propia clave.
  - `languages_match`: mismas claves en `es` y `en`; mismas variables en cada una (solo `.one` puede omitir `{n}`); todo `.one` tiene su `.other` y al revés.
  - `code_and_catalog_match`: busca `t!("…"` en Rust y `tr("…"` en Swift, también con saltos tras el paréntesis y sin contar pruebas ni comentarios. Toda clave usada existe, y no se permite un primer argumento que no sea un literal. Si `ANT_ROOT` está definida mira `rust/core/src`, `rust/ffi/src`, `rust/linux/src` y `Sources`, y además exige que ninguna clave sobre; si no, solo el propio motor.
- [x] **Step 2:** en `Tools/env.sh`, `engine_tests` pasa sus argumentos a `cargo test` y define `ANT_ROOT=$PWD`. En `linux/test.sh`, `ANT_ROOT=/src` para `cargo test`. Ejecutar `bash -c 'source Tools/env.sh; engine_tests catalog'` → falla.
- [x] **Step 3: Construir.** Los dos archivos empiezan solo con un comentario: cada tarea añade las claves que usa. Se incluyen con `include_str!` y se leen una vez con `OnceLock`. `fill` recorre la frase una sola vez, sin `replace` encadenados.
- [x] **Step 4:** el mismo comando → pasa.

### Task 2: Elegir el idioma

**Files:** Modify `rust/core/src/lang.rs`, `rust/core/src/config.rs`, `rust/core/src/session.rs`, `Resources/config.example`, `rust/linux/data/config.example`. Create `rust/core/src/tests/lang.rs`.

**Interfaces — Consumes:** Task 1. **Produces:**
- `lang::choose(forced: Option<&str>, configured: Option<Lang>, system: &[String]) -> Lang`: las reglas completas.
- `lang::from_environment(var: impl Fn(&str) -> Option<String>) -> Vec<String>`: las reglas de Linux.
- `lang::start(system: &[String]) -> Lang`: lee la variable y el archivo, y fija el idioma. Solo cuenta la primera llamada. Mientras `const DETECT: bool = false`, pasa a `choose` la lista `["es"]`.
- `config::language_in(text: &str) -> Option<Lang>`: la última línea `language`; `None` es `auto`.

- [x] **Step 1: Pruebas que fallan** en `tests/lang.rs`:
  - `parses_tags`: `es`, `es_CO.UTF-8`, `es-419` y `ES` son español; `en-GB`, inglés; `fr`, `C`, `est` y vacío, ninguno.
  - `chooses`: (`en`, `Es`, `[es]`) → En; (`xx`, `Es`, `[en]`) → Es; (nada, nada, `[fr, es-CO, en]`) → Es; (nada, nada, `[fr]`) → En; (nada, nada, `[]`) → En.
  - `reads_the_environment`: `LC_ALL` gana a `LC_MESSAGES` y esta a `LANG`; una vacía no cuenta; `LANGUAGE=fr:es` con `LANG=en_US.UTF-8` da `[fr, es, en_US.UTF-8]`; con `LANG=C` o `POSIX`, lista vacía aunque haya `LANGUAGE`; `C.UTF-8` cuenta como `C`; nada definido, lista vacía.
  - `finds_the_setting`: `language = en`, `language = "en"`, comentada, repetida (`es`, `en` → En; `en`, `xx` → `None`), `auto` y vacía.
  - `config_reports_a_bad_language`: `language = xx\nfont-size = 15` da un error que nombra `language` y conserva 15; `auto`, `es`, `en` y vacía, ninguno.
  - `the_shell_does_not_see_the_override`: `child_environment()` no contiene `ANTTERM_LANGUAGE`.
- [x] **Step 2:** `engine_tests lang` → falla.
- [x] **Step 3: Construir.** `Config::set` solo valida `language`: el valor lo usa `lang`, no la estructura `Config`. En los dos ejemplos, al principio:
  ```
  # Idioma de la app: auto, es o en. Se aplica al reiniciar. El inglés aún está incompleto; de momento, auto es español.
  # language = auto
  ```
- [x] **Step 4:** `engine_tests lang` → pasa.

### Task 3: Frases, errores y avisos

**Files:** Modify `config.rs`, `editor.rs`, `git/{command,pr,repo}.rs`, `history.rs` (errores), `notify.rs`, `tabs.rs`, los dos catálogos, y `tests/{notify,git,tabs}.rs`.

**Interfaces — Consumes:** `t!`, `lang::with`. No cambia ninguna firma pública.

- [x] **Step 1: Prueba que falla** `messages_follow_the_language`, en cada archivo de pruebas. Con `Lang::En`: un comando con código 101 da «Failed (101)…»; uno sin nombre, «✓ Command»; `TabColor::Red.label()`, «Red»; un `CommandResult` caducado, «The operation took too long and was canceled.»; `Config::parse("x")`, «Line 1: missing “=”».
- [x] **Step 2:** `engine_tests messages_follow` → falla.
- [x] **Step 3: Pasar los textos al catálogo.** El español es el texto actual, letra por letra. El inglés:

| Clave | Inglés |
|---|---|
| `config.unreadable` | Couldn’t read {path} |
| `common.write_failed` | Couldn’t write {path}: {error} |
| `config.read_only` | {path} is read-only |
| `config.missing_equals` | missing “=” |
| `config.line` | Line {line}: {error} |
| `config.bad_value` | invalid value for {key}: {value} |
| `config.unknown_theme` | unknown theme: {value} (available: {themes}) |
| `config.unknown_editor` | unknown editor: {value} (a command with {{file}}, {{line}}, and {{column}} also works) |
| `config.bad_keybind` | invalid shortcut: {value} |
| `config.unknown_action` | unknown action: {action} |
| `config.unknown_key` | unknown key: {key} |
| `editor.none` | No known editor is installed. Set yours in the configuration with `editor`. |
| `editor.missing` | Can’t find the editor “{name}”. Change it in the configuration with `editor`. |
| `editor.open_failed` | Couldn’t open “{name}”: {error} |
| `editor.file_failed` | “{name}” couldn’t open the file ({status}). |
| `git.timed_out` | The operation took too long and was canceled. |
| `git.exit_code` | The command exited with code {code}. |
| `git.not_found` | git wasn’t found |
| `git.gh_not_found` | gh wasn’t found |
| `git.new_folder` | New untracked folder: {path} |
| `git.no_trash` | The trash isn’t available. |
| `git.detached` | HEAD isn’t on any branch. |
| `git.no_remote` | The repository has no remotes. |
| `git.bad_branch_name` | “{name}” isn’t a valid branch name. |
| `git.mixed_selection` | The selection mixes regular and merge commits; apply them separately. |
| `history.use_failed` | Couldn’t use {path}: {error} |
| `history.create_failed` | Couldn’t create {path}: {error} |
| `history.delete_failed` | Couldn’t delete {path}: {error} |
| `history.bad_id` | Invalid identifier |
| `notify.label_done`, `label_failed`, `label_asked` | finished, failed, notice |
| `notify.command` | Command |
| `notify.done` | Finished |
| `notify.failed` | Failed ({code}) |
| `tabs.file_header` | # antTerm: pinned tabs |
| `color.red` … `color.gray` | Red, Orange, Yellow, Green, Cyan, Blue, Purple, Gray |

- [x] **Step 4:** `engine_tests` entero → pasa sin cambiar ningún texto español de las pruebas.

### Task 4: Tarjetas, fechas y shell

**Files:** Modify `card_view.rs`, `history.rs` (fechas), `session.rs`, los catálogos y `tests/{cards,history,pty}.rs`.

**Interfaces — Consumes:** `t!`, `lang::with`. **Produces:** `slots(cols: usize) -> Vec<(CardAction, &'static str)>`, privada. `duration_text`, `day_label`, `time_label` y `note` conservan su firma.

- [x] **Step 1: Pruebas que fallan:**
  - `cards_in_english`: «Interrupted · 3.0 s», «Suspended · 5.0 s», «Error 1», «1 location», «2 locations», «2 min 5 s», «1 h 3 min».
  - `labels_fit_in_every_language`: para cada idioma y cada ancho mínimo (22, 31, 41 y 69), lo que queda tras los botones y un separador da para el resultado más largo de ese idioma y para «Error 255».
  - `buttons_do_not_move_in_english`: la comprobación actual de posiciones, con `Lang::En`.
  - `dates_in_english`: «Today», «Yesterday», «Monday, Dec 21», «Monday, Dec 21, 2020» si es de otro año, y nota «Previous session · Dec 21, 2026, 12:00». Los casos españoles actuales no cambian.
  - `a_missing_shell_says_so_in_english`, en `tests/pty.rs`: un comando inexistente muestra «antTerm: couldn’t run the shell».
- [x] **Step 2:** `engine_tests english` → falla.
- [x] **Step 3: Construir.** Claves nuevas:

| Clave | Español | Inglés |
|---|---|---|
| `cards.command`, `output`, `repeat` | Comando, Salida, Repetir | Command, Output, Repeat |
| `cards.copy_command`, `copy_output` | Copiar comando, Copiar salida | Copy command, Copy output |
| `cards.error` | Error {code} | Error {code} |
| `cards.interrupted`, `suspended` | Interrumpido, Suspendido | Interrupted, Suspended |
| `cards.locations.one`, `.other` | 1 ubicación, {n} ubicaciones | 1 location, {n} locations |
| `time.tenths` | {s},{d} s | {s}.{d} s |
| `time.seconds`, `minutes`, `hours` | {s} s; {m} min {s} s; {h} h {m} min | igual |
| `date.today`, `yesterday` | Hoy, Ayer | Today, Yesterday |
| `date.day` | {weekday} {day} {month} | {weekday}, {month} {day} |
| `date.day_year` | {weekday} {day} {month} {year} | {weekday}, {month} {day}, {year} |
| `date.note` | Sesión anterior · {day} {month} {year}, {time} | Previous session · {month} {day}, {year}, {time} |
| `date.sunday` … `date.saturday` | domingo … sábado | Sunday … Saturday |
| `date.jan` … `date.dec` | ene … dic | Jan … Dec |
| `shell.failed` | antTerm: no se pudo ejecutar el shell | antTerm: couldn’t run the shell |

  En `session.rs`, `spawn` recibe el mensaje ya montado con `\r\n` como `&[u8]`; después de `fork` solo se escribe.
- [x] **Step 4:** `engine_tests` entero → pasa.

### Task 5: Puente y arranque

**Files:** Modify `rust/ffi/src/lib.rs`, `Sources/CAnt/ant.h`, `Sources/TerminalCore/{Notice,Session}.swift`, `Sources/antTerm/main.swift`, `rust/linux/src/main.rs`, `rust/linux/src/smoke.rs`, `linux/input-test.py`, `Tools/test.sh`, `Tests/TerminalCoreTests/TerminalTests.swift`. Create `rust/ffi/src/lang.rs`, `Sources/TerminalCore/Language.swift`.

**Interfaces — Consumes:** `lang::start`, `lang::from_environment`, `catalog::fill`. **Produces:**
- C: `AntBuf ant_language_start(p, n)`, que recibe la lista de lenguas y devuelve `es` o `en`; `AntBuf ant_text(p, n)`, que recibe clave y pares nombre-valor.
- Swift: `public enum Language { public static func start(_ system: [String] = Locale.preferredLanguages) -> String }` y `public func tr(_ key: String, _ vars: [String: CustomStringConvertible] = [:]) -> String`.

- [x] **Step 1: Pruebas que fallan:** `textsCrossTheBridge`: `tr("cards.locations", ["n": 1])` es «1 ubicación» y con 3, «3 ubicaciones»; `tr("git.bad_branch_name", ["name": "{n}"])` es «“{n}”» con comillas españolas; una clave inexistente vuelve igual; las etiquetas de `Notice.Mark` no cambian.
- [x] **Step 2:** `Tools/test.sh --filter textsCrossTheBridge` → falla.
- [x] **Step 3: Construir.**
  - `Notice.Mark.label` y `SessionError.description` (clave nueva `shell.pty_failed`: «No se pudo crear el PTY: {error}», «Couldn’t create the PTY: {error}») usan `tr`.
  - `main.swift`: `Language.start()` justo después de atender `--config` y antes de `NSApplication.shared`.
  - `main.rs` de Linux: `lang::start(&from_environment(…))` como primera línea de `main`.
  - Las pruebas fijan `ANTTERM_LANGUAGE=es` si no viene dada: `Tools/test.sh`, `linux/input-test.py` y, con `--smoke-test`, cada app antes de llamar a `start`.
- [x] **Step 4:** `Tools/test.sh` → pasa.

### Task 6: Comprobación entera

- [x] `Tools/test.sh`; `Tools/build.sh` y prueba de humo de Mac → «HUMO: OK»; `Tools/test-linux.sh` → sin fallos; `Tools/test-nix.sh` → sin fallos.
- [x] En Mac y Linux, con una configuración de prueba y `language = en`: una tarjeta interrumpida dice «Interrupted», un error de configuración sale en inglés y `echo $LANG $ANTTERM_LANGUAGE` da lo mismo que con `es`. El resto sigue en español: es lo esperado en esta fase. Cubierto en las fases 2 y 3 por los recorridos en inglés de Mac y de Linux.
- [x] Buscar en `rust/core/src`, sin pruebas ni comentarios, literales con tildes, «» o frases en español: solo quedan los `panic!` internos.
- [x] Revisión independiente, una pasada de correcciones con prueba previa y mensaje de commit.
