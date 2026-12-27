# Idiomas, fase 2 (Mac): plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [x]`) syntax for tracking.

**Goal:** que con `language = en` toda la app de Mac esté en inglés, incluido lo que pone macOS, y que en español siga igual.

**Architecture:** la app pide sus textos con `tr("clave")`, que ya existe. Al arrancar indica a macOS el idioma elegido, solo en memoria. Una prueba estática impide que vuelvan a escribirse textos en el código, y un recorrido en inglés dentro de la prueba de humo lo comprueba en pantalla.

**Tech Stack:** Swift (AppKit y SwiftUI), Rust para el catálogo. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-26-idiomas-design.md`. **Textos:** `docs/superpowers/plans/2026-12-27-idiomas-fase-2-textos.md`, que fija las claves y las dos traducciones.

## Global Constraints

- Se sigue en la rama `feature/idiomas`. Los commits los hace el usuario: cada tarea acaba con pruebas en verde.
- `auto` sigue siendo español hasta el final de la fase 3.
- En español no cambia nada visible, salvo las cuatro frases marcadas con ◆, que corrigen plurales («1 proceso(s)», «1 pestañas»).
- Las claves se escriben enteras: `tr("git.stage_file", …)`, nunca `tr("git." + x)`.
- No se guarda nada en las preferencias del usuario.
- Los nombres de ramas, rutas y commits se muestran tal cual, sin interpretarlos como Markdown.

## Review Focus

1. **Rama o archivo con `*`, `_` o `` ` ``:** `Text("literal \(x)")` y `Text(tr(…))` no tratan igual el Markdown. Solo dos frases lo necesitan, por el `` `cd` `` y el `` `gh` ``, y no llevan variables. → tarea 4.
2. **`LANG` del shell:** al declarar los idiomas y forzar uno, `Locale.current` cambia (de `es_CO` a `en_CO`, comprobado). El shell debe recibir lo mismo que hoy. → tarea 1.
3. **Menús buscados por su título:** `buildMenus` encuentra «Visualización» y «Panel Git» por el texto; en inglés fallaría al arrancar. → tarea 2.
4. **Textos más largos en la ventana estrecha:** panel Git a 280 puntos y barra vertical a 120. Se recortan con «…», sin tapar botones. → tareas 3, 4 y 5.
5. **Recargar la configuración con otro `language`:** los menús no se quedan a medias entre dos idiomas. → tarea 5.

## Tareas

### Task 1: Idioma de macOS y `LANG` del shell

**Files:** Modify `Sources/TerminalCore/{Language,Session}.swift`, `Sources/antTerm/main.swift`, `Resources/Info.plist`, `Tests/TerminalCoreTests/TerminalTests.swift`.

**Interfaces — Consumes:** `Language.start(_:) -> String`. **Produces:**
- `Language.tag(for id: String, among system: [String]) -> String`: la primera etiqueta del sistema con esa lengua, para conservar la región; si no hay, `id`.
- `Language.tellSystem(_ id: String)`: pone `AppleLanguages` en `UserDefaults.argumentDomain`, en memoria y sin perder lo que ya haya en ese dominio.
- `Session.shellLanguage(region: String?, installed: (String) -> Bool) -> String`: el valor de `LANG`.

- [x] **Step 1: Pruebas que fallan** en `LanguageTests`:
  - `keepsTheRegion`: («es», [`fr`, `es-CO`, `es`]) → `es-CO`; («en», [`es-CO`]) → `en`; («es», []) → `es`.
  - `shellLanguageIgnoresTheApp`: `es_CO` instalado → `es_CO.UTF-8`; `es_CO@calendar=x` → `es_CO.UTF-8`; no instalado o `nil` → `en_US.UTF-8`.
- [x] **Step 2:** `Tools/test.sh --filter LanguageTests` → falla.
- [x] **Step 3: Construir.**
  - `Session` toma la región de `UserDefaults.standard.string(forKey: "AppleLocale")` y, si no hay, de `Locale.current`. Se calcula una vez.
  - `main.swift`: `--config`, `Language.start()`, `tellSystem`, `--help` y por último `NSApplication.shared`. Las lenguas del sistema se leen antes de llamar a `tellSystem`.
  - `Info.plist`: `CFBundleDevelopmentRegion` = `en` y `CFBundleLocalizations` = `en`, `es`.
- [x] **Step 4:** `Tools/test.sh` → pasa.

### Task 2: Aplicación y menús

**Files:** Modify `AppDelegate.swift`, `main.swift`, `rust/core/locales/{es,en}.txt`, `rust/core/src/tests/catalog.rs`.

**Interfaces — Produces:** en `tests/catalog.rs`, `swift_has_no_loose_texts`, con la lista de archivos que ya se han pasado; cada tarea añade los suyos.

- [x] **Step 1: Prueba que falla.** `swift_has_no_loose_texts`, solo con `ANT_ROOT`: en los archivos de la lista, sin comentarios ni líneas con `NSLog` o `print("AVISO`, ningún literal contiene `áéíóúñ¿¡«»` ni coincide entero con un texto de `es.txt` que en inglés sea distinto. Empieza con `AppDelegate.swift` y `main.swift`.
- [x] **Step 2:** `bash -c 'source Tools/env.sh; engine_tests catalog'` → falla y nombra los literales.
- [x] **Step 3: Construir.** Secciones «Comunes», «Aplicación» y «Menús» de la tabla.
  - `buildMenus` guarda el menú de visualización en una variable y busca «Panel Git» por su acción, `toggle_git_panel`, no por el título.
  - Los avisos de dos frases las unen con `\n` en el código; cada frase es una clave.
- [x] **Step 4:** `engine_tests catalog` y la prueba de humo → pasan.

### Task 3: Pestañas, histórico, tareas y terminal

**Files:** Modify `TabBar.swift`, `TerminalWindow.swift`, `Recorder.swift`, `HistoryWindow.swift`, `TasksWindow.swift`, `TerminalView.swift`, los catálogos y la lista de la prueba.

- [x] **Step 1:** añadir los seis archivos a la lista; `engine_tests catalog` → falla.
- [x] **Step 2: Construir** las secciones «Pestañas y grupos», «Histórico y tareas» y «Terminal». El nombre automático de un grupo se crea en el idioma activo y no cambia después.
- [x] **Step 3:** `engine_tests catalog` y la prueba de humo → pasan.

### Task 4: Panel Git

**Files:** Modify `GitPanelModel.swift`, `GitPanelView.swift`, los catálogos y la lista de la prueba.

- [x] **Step 1:** añadir los dos archivos a la lista; `engine_tests catalog` → falla.
- [x] **Step 2: Construir** las tres secciones del panel.
  - `GitPanelModel.Tab` deja de llevar textos como valor.
  - `info(_:)` y el texto de `git.no_repository_hint` usan `Text(LocalizedStringKey(tr(…)))`, para que `` `cd` `` y `` `gh` `` sigan viéndose como código. Todo lo demás, `Text(tr(…))`.
  - `age` usa `Locale(identifier: Language.current)`: propiedad nueva de `Language` con el valor que devolvió `start`.
  - `git.assumed_base` se añade detrás de « · », como ahora.
- [x] **Step 3: Prueba** en la de humo: una rama `_cart_` y un archivo `*new*.txt` se ven con sus símbolos en las capturas del recorrido en inglés (Git no admite `*` en ramas).
- [x] **Step 4:** `engine_tests catalog` y la prueba de humo → pasan.

### Task 5: Recorrido en inglés

**Files:** Modify `SmokeTest.swift`, `README.md` (cómo lanzarlo).

**Interfaces — Produces:** `ANTTERM_LANGUAGE=en antTerm --smoke-test CARPETA` ejecuta `englishSteps()` en vez de `steps()`.

- [x] **Step 1: Construir `englishSteps()`**, con el repositorio de `gitSteps`. Comprueba:
  - Ningún título de menú, ni de sus submenús, es igual a una clave ni contiene `áéíóúñ¿«`. El primer nivel es «antTerm, File, Edit, View, Panes, Window».
  - Lo que añade macOS también está en inglés: el botón de una `NSAlert` sin botones propios dice «OK».
  - Los títulos y ayudas de la barra de pestañas y de las ventanas de histórico y tareas cumplen lo mismo.
  - Recargar la configuración con `language = es` no cambia ningún título de menú.
  - `echo $LANG` en el shell da lo mismo que calcula `Session.shellLanguage` para el sistema.
  - Capturas: ventana, histórico vacío y con datos, tareas, y panel Git en sus tres secciones, a 280 puntos y al ancho normal; barra vertical a 120.
- [x] **Step 2:** lanzarlo en inglés → «HUMO: OK»; lanzar el de siempre → «HUMO: OK».
- [x] **Step 3: Mirar cada captura en inglés:** ningún texto en español, ninguna clave a la vista, nada cortado de forma que no se entienda. Los textos de SwiftUI solo se comprueban aquí y con la prueba estática, porque no se pueden leer desde dentro de la app.

### Task 6: Comprobación entera

- [x] A la vez: `Tools/test.sh` y `Tools/test-linux.sh`. Después, `Tools/build.sh` y las dos pruebas de humo.
- [x] La casilla pendiente de la fase 1, en Mac: con `language = en` en un archivo de configuración, una tarjeta interrumpida dice «Interrupted» y un error de configuración sale en inglés.
- [x] `defaults read dev.antterm.app AppleLanguages` da lo mismo que antes de empezar.
- [x] Revisión independiente, una pasada de correcciones con prueba previa y mensaje de commit.
