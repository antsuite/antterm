# Idiomas, fase 3 (Linux y detección automática): plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que la app de Linux y sus instaladores salgan en español o en inglés, y que `auto` siga por fin el idioma del sistema en Mac y en Linux.

**Architecture:** la app de Linux pide sus textos con `t!`, igual que el motor, y comparte las claves con la de Mac. Los instaladores llevan sus dos idiomas dentro, porque se ejecutan sin el motor. La detección ya está escrita y probada desde la fase 1: el último paso solo quita el interruptor que la frena.

**Tech Stack:** Rust y GTK 4, `sh`. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-26-idiomas-design.md`. **Textos:** `docs/superpowers/plans/2026-12-27-idiomas-fase-3-textos.md`.

## Global Constraints

- Se sigue en la rama `feature/idiomas`. Los commits los hace el usuario: cada tarea acaba con pruebas en verde.
- La detección se activa solo en la última tarea de construcción, cuando no quede ningún texto sin traducir.
- En español no cambia nada visible, salvo las dos frases marcadas con ◆.
- Las claves se escriben enteras, y una frase completa es una clave: no se unen trozos traducidos.
- Los textos que pone GTK por su cuenta (diálogo «Acerca de», menú de los campos de texto, nombres de teclas en los menús) siguen el idioma del sistema. No se tocan variables que herede el shell.
- `instalar.sh` conserva su nombre y `--quitar`.
- Las pruebas con contenedores usan solo la imagen `antterm-dev`. Nada de descargas nuevas sin preguntar.

## Review Focus

1. **Sistema en un tercer idioma, sin idioma o con `LANG=C`:** inglés, también en los instaladores. → tareas 4 y 5.
2. **Quien ya usa antTerm con el sistema en inglés y sin `language`:** al actualizar pasa de español a inglés. Es lo buscado, y `language = es` lo deja como estaba. Los grupos y pestañas guardados conservan su nombre. → tarea 5.
3. **Comparaciones con un texto visible:** `ui::explain` busca el elemento de menú por su título, y `history.rs` y `tasks.rs` usan «vacío» y «lista» como nombres internos. Ninguna lógica debe depender del idioma. → tareas 1 y 3.
4. **Textos más largos en el panel Git a 280 puntos y en la barra vertical a su mínimo:** GTK ensancha la ventana en vez de recortar. El inglés puede pedir, como mucho, 20 puntos más que el español. → tarea 3.
5. **Instalar en una ruta con espacios y quitar con las dos opciones:** todo desaparece y la configuración se conserva. → tarea 4.

## Tareas

### Task 1: Aplicación, menús y ventanas de Linux

**Files:** Modify `rust/linux/src/{main,ui,window,tabbar,view,history,tasks,recorder}.rs`, `rust/core/locales/{es,en}.txt`, `rust/core/src/catalog.rs`, `rust/core/src/tests/catalog.rs`.

**Interfaces — Produces:**
- `catalog::foreign(text: &str, lang: Lang) -> Option<String>`: la primera palabra de más de tres letras que solo sale en el catálogo del otro idioma. La usan la prueba estática y la tarea 3; sustituye a `spanish_words` de las pruebas.
- `rust_has_no_loose_texts`, en las pruebas: como la de Swift, con la lista de archivos ya pasados.

- [x] **Step 1: Pruebas que fallan.**
  - `finds_foreign_words`: `foreign("Cerrar pestaña", En)` → «cerrar»; `foreign("Close tab", En)` → `None`; `foreign("~/tienda", En)` → `None`.
  - `rust_has_no_loose_texts`, con los ocho archivos. El lector de literales entiende `'"'`, `r#"…"#` y la barra al final de línea; se salta `.expect(` y no mira `smoke`.
  - `rust_gives_every_variable`: cada `t!("clave", x = …)` de `rust/` da las variables que pide su texto, fuera de las carpetas de pruebas.
- [x] **Step 2:** `bash -c 'source Tools/env.sh; engine_tests catalog'` → falla y nombra los literales.
- [x] **Step 3: Construir** con las claves que ya existen y la sección «Aplicación y menús».
  - `HELP` deja de ser una constante y se pide después de `lang::start`.
  - Los nombres internos «vacío» y «lista» pasan a `empty` y `list`.
  - «No hay tareas…» une `tasks.none` y `tasks.sources` con `\n\n`.
- [x] **Step 4:** `engine_tests catalog` → pasa. `Tools/linux.sh cargo build --locked -p antterm` → compila.

### Task 2: Panel Git de Linux

**Files:** Modify `rust/linux/src/panel.rs`, los catálogos y la lista de la prueba.

- [x] **Step 1:** añadir `panel` a la lista; `engine_tests catalog` → falla.
- [x] **Step 2: Construir** con las claves de la fase 2 y la sección «Panel Git».
  - Los contadores usan `git.own_commits`, `git.in_progress_conflicts`, `pr.checks_*` y `git.*_file`, no trozos sueltos.
  - ` ▾` y `✓ ` se añaden en el código.
  - `age` conserva sus tramos: minutos, horas, días, semanas, meses y años.
- [x] **Step 3:** `engine_tests catalog` → pasa. `Tools/test-linux.sh` → pasa en español con los mismos resultados que ahora.

### Task 3: Recorrido en inglés en Linux

**Files:** Create `rust/linux/src/smoke/english.rs`. Modify `smoke.rs`, `linux/test.sh`, `linux/test-nix.sh`.

**Interfaces — Consumes:** `catalog::foreign`. **Produces:** `ANTTERM_LANGUAGE=en antterm --smoke-test CARPETA` ejecuta `english::english(&t)` en lugar del recorrido de siempre.

- [x] **Step 1: Construir el recorrido.** Una función reúne los textos de una ventana: etiquetas, botones, ayudas, textos de fondo de los campos, títulos y modelos de menú con sus submenús. Falla si alguno contiene una palabra española según `foreign`, un signo de `áéíóúñ¿¡«»`, una clave sin traducir o una variable entre llaves. Se pasa por:
  - la ventana con sus menús, una tarjeta interrumpida («Interrupted») y el buscador;
  - pestañas: una fijada, un grupo llamado «Group» y la barra vertical a su ancho mínimo;
  - histórico, vacío y con una pestaña de dos paneles; tareas, con y sin ellas;
  - panel Git sin repositorio y sus tres secciones, con cambios, una rama por detrás de su origen, un conflicto, una PR y el formulario de PR nueva; todo a 460 y a 280 puntos. A 280, el panel ya medía 310 en español cuando se ven todos sus botones; en inglés son 319 (323 con el GTK de Nix), y la prueba no deja pasar de 330.
- [x] **Step 2:** comprobar que detecta: con «Copiar» escrito a mano en el código del menú, falla; se deshace. Un texto sin traducir en `en.txt` lo encuentra la prueba `english_is_translated`, porque el recorrido aprende de ese archivo las palabras inglesas.
- [x] **Step 3:** `linux/test.sh` lo lanza a la vez que las demás partes, con capturas en `interna-en`. `linux/test-nix.sh`, igual.
- [x] **Step 4:** `Tools/test-linux.sh` → pasa. Mirar todas las capturas de `build/pruebas-linux/interna-en`.

### Task 4: Escritorio e instaladores

**Files:** Create `linux/test-instalar.sh`. Modify `rust/linux/data/dev.antterm.app.desktop`, `linux/instalar.sh`, `linux/install.sh`, `linux/test.sh`.

- [x] **Step 1: Prueba que falla.** `linux/test-instalar.sh BINARIO` monta un paquete de mentira y lo instala con `env -i` en una ruta con espacios. Comprueba:

  | Entorno | Idioma |
  |---|---|
  | `LANG=es_CO.UTF-8` | español |
  | `LANG=en_US.UTF-8`, `LANG=de_DE.UTF-8`, `LANG=est_EE`, sin variables | inglés |
  | `LANG=C.UTF-8 LANGUAGE=es` | inglés |
  | `LANG=es_ES LC_ALL=en_US` | inglés |
  | `LANG=es_ES LANGUAGE=de:en` | inglés |
  | `LANG=de_DE LANGUAGE=de:es` | español |

  También que `--quitar` y `--uninstall` borran los mismos archivos y dejan la configuración, que `Exec` lleva la ruta completa, y que el `.desktop` tiene los campos de la tabla con y sin `[es]`.
- [x] **Step 2:** `Tools/linux.sh` con esa prueba → falla.
- [x] **Step 3: Construir.** Los dos instaladores llevan la misma función, ya probada con estos casos:

  ```sh
  # El idioma del sistema, con las mismas reglas que la app.
  lang() {
    tag=${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}
    case ${tag%%.*} in ''|C|POSIX) echo en; return ;; esac
    IFS=:
    for t in ${LANGUAGE:-} $tag; do
      case $t in
        [eE][sS]|[eE][sS][_.@-]*) echo es; return ;;
        [eE][nN]|[eE][nN][_.@-]*) echo en; return ;;
      esac
    done
    echo en
  }
  ```

  Se llama siempre como `$(lang)`, para que el cambio de `IFS` no salga de ella.
- [x] **Step 4:** la prueba pasa y queda dentro de `linux/test.sh`.

### Task 5: Activar la detección

**Files:** Modify `rust/core/src/lang.rs`, `rust/core/src/tests/lang.rs`, `Resources/config.example`, `rust/linux/data/config.example`, `linux/test-instalar.sh`, `docs/superpowers/plans/2026-12-26-idiomas-fase-1.md`.

- [x] **Step 1: Prueba que falla**, con la app real y `--help`, que no necesita pantalla. En Linux, dentro de `linux/test-instalar.sh`, los casos de la tabla anterior dan «Uso:» o «Usage:», y además:
  - `language = es` con el sistema en inglés → español, y al revés;
  - `ANTTERM_LANGUAGE=en` manda sobre los dos.

  En Mac, a mano: `antTerm -AppleLanguages '(en-GB, es)' --help` → inglés, `'(es-CO)'` → español y `'(de)'` → inglés, todos con una configuración vacía.
- [x] **Step 2: Construir.** Quitar `DETECT` y su comentario: `start` pasa `system` a `choose`. En los dos `config.example`, la nota queda en «Idioma de la app: auto, es o en. Con auto, el del sistema. Se aplica al reiniciar.»
- [x] **Step 3:** las pruebas pasan. Buscar con `grep` que no quede ninguna otra mención a que `auto` sea español.

### Task 6: Dos arreglos en Mac (propuesta)

Salieron en la revisión de la fase 2. Se pueden quitar del plan sin afectar al resto.

**Files:** Modify `Sources/GitKit/Repository.swift`, `Sources/antTerm/GitPanelModel.swift`, `Sources/antTerm/SmokeTest.swift`, `rust/core/locales/en.txt`.

- [x] Al abortar, continuar u omitir, el panel dice «cherry-pick --2…». Debe decir «--abort», «--continue» o «--skip», como en Linux. La prueba de humo mira `busy` al abortar, antes de corregirlo.
- [x] `git.fetched` en inglés pasa a «Fetched from the remote.»: el texto actual afirma que la rama está al día, y puede no estarlo.

### Task 7: Comprobación entera

- [x] A la vez: `Tools/test.sh` y `Tools/test-linux.sh`. Después, `Tools/build.sh` y las dos pruebas de humo de Mac.
- [x] `Tools/test-nix.sh`: no se ha repetido desde antes de la fase 2. Si pide descargar algo fuera de Podman, preguntar.
- [x] La casilla pendiente de la fase 1: en Linux, con `language = en`, `echo $LANG` da lo mismo que con `es` y `ANTTERM_LANGUAGE` no llega al shell.
- [x] Revisión independiente, una pasada de correcciones con prueba previa y mensaje de commit.

**Queda para la fase 4:** la configuración de ejemplo en inglés, la web, el README, las notas de las versiones y la descripción del paquete Nix. Hasta entonces, quien use antTerm en inglés verá en español los comentarios de su archivo de configuración, así que conviene publicar versión después de la fase 4.
