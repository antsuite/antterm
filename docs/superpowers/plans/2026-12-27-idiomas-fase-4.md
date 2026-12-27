# Idiomas, fase 4 (fuera de la app): plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** que quien no lee español pueda encontrar, instalar, configurar antTerm e informar de fallos.

**Architecture:** cada documento tiene una versión por idioma, sin generador. La configuración de ejemplo se elige según el idioma activo al crear el archivo. La página inglesa es otro HTML que comparte estilo y script con la española.

**Tech Stack:** Rust, Swift, HTML, Markdown y Python. Sin dependencias nuevas.

**Spec:** `docs/superpowers/specs/2026-12-26-idiomas-design.md`. **Textos:** `docs/superpowers/plans/2026-12-27-idiomas-fase-4-textos.md`.

## Global Constraints

- Se sigue en la rama `feature/idiomas`. Los commits, la fusión, las etiquetas y la publicación los hace el usuario.
- Una configuración que ya existe no se toca ni se traduce.
- Se conservan las direcciones publicadas: la web española en la raíz, `fallo.yml`, `idea.yml`, `SUMAS-SHA256.txt`, `AVISOS-TERCEROS.txt` e `instalar.sh`.
- La web sigue sin dependencias, cookies ni redirección automática por idioma.
- Los nombres de la interfaz en los textos ingleses son los de `en.txt`.
- Los comentarios del código y los documentos internos siguen en español.
- Las pruebas con contenedores usan las imágenes que ya hay. Ninguna descarga nueva sin preguntar.

## Review Focus

1. **Cambiar la posición de las pestañas desde el menú sin tener configuración:** se crea el archivo en el idioma activo y la opción queda junto a su ejemplo. Una frase inglesa que empiece por `clave =` desviaría la línea. → tarea 1.
2. **Una opción nueva añadida solo a uno de los cuatro ejemplos:** debe fallar una prueba. → tarea 1.
3. **Enlaces al README que ya existen:** al pasar a inglés, `#compilar-y-ejecutar` y `#paquete-nix-y-antos` dejan de existir en `README.md`. La web española debe apuntar a `README.es.md`. → tareas 2 y 3.
4. **La web se publica al llegar a `master`, y la versión, al subir la etiqueta:** entre medias, la página inglesa describiría una descarga que aún es solo en español y no entiende `--uninstall`. → tarea 5.
5. **Pantalla estrecha:** el enlace de idioma no puede descolocar la barra a 320 puntos. → tarea 3.

## Tareas

### Task 1: Configuración de ejemplo

**Files:** Create `Resources/config.es.example`, `rust/linux/data/config.es.example`. Modify los dos `config.example`, `rust/linux/src/main.rs`, `rust/linux/src/smoke/english.rs`, `Sources/antTerm/{AppDelegate,SmokeTest}.swift`, `Tools/build.sh`, `Tools/paquete.sh`. Create `rust/core/src/tests/config.rs`, declarado en `tests/mod.rs`.

**Decisión:** `config.example` pasa a estar en inglés y `config.es.example` lleva el español actual, igual que `README.md` y `README.es.md`.

- [ ] **Step 1: Pruebas que fallan**, en el motor, leyendo los archivos desde `ANT_ROOT`:
  - `config_examples_match`: en cada sistema, los dos idiomas tienen las mismas líneas `# clave = valor`, en el mismo orden, y el mismo número de líneas.
  - `config_examples_are_valid`: al quitar `# ` a esas líneas, `Config::parse` no da errores. Las de `keybind` se comprueban también.
  - `config_examples_take_values`: para cada clave salvo `keybind`, `with_value` pone la línea nueva justo debajo de su ejemplo.
  - `config_example_is_english`: ningún comentario inglés contiene `áéíóúñ¿¡«»`.
- [ ] **Step 2:** `bash -c 'source Tools/env.sh; engine_tests config_example'` → falla porque faltan los archivos.
- [ ] **Step 3: Construir.** En Linux, una función `template() -> &'static str` elige con `lang::current()` y sustituye a los dos `include_str!`. En Mac, `template` busca `config.es.example` si `Language.current` es `es` y `config.example` si no. Los dos archivos van en la app y en el paquete de Linux.
- [ ] **Step 4:** las pruebas pasan. Los recorridos en inglés de Mac y Linux crean la configuración desde cero, cambian `tab-position` y comprueban que la primera línea es «# antTerm configuration…». Los recorridos en español, lo mismo con «# Configuración de antTerm…».

### Task 2: README

**Files:** Rename `README.md` → `README.es.md`. Create `README.md`.

- [ ] **Step 1:** poner al día el español antes de traducir: recuentos de pruebas de la última ejecución, la opción `language`, el recorrido en inglés de Linux, los instaladores y los nombres de los archivos de ejemplo.
- [ ] **Step 2:** traducir con el glosario. Arriba de cada uno, un enlace al otro. Los enlaces a la web, los formularios y las notas van a la versión de su idioma.
- [ ] **Step 3: Comprobar** con un guion de usar y tirar que los dos tienen los mismos niveles de título, tablas con las mismas filas y bloques de código con las mismas órdenes; que toda ancla y ruta local existe; y que cada nombre de menú o botón entre comillas del inglés está en `en.txt`.
- [ ] **Step 4:** una lectura entera del inglés, seguida, sin mirar el español.

### Task 3: Web

**Files:** Create `web/en/{index.html,ventana.webp,tarjetas.webp,git.webp}`. Modify `web/{index.html,descargas.js,estilo.css}`.

- [ ] **Step 1: Capturas.** En una copia del proyecto fuera del repositorio, el recorrido de Mac monta el repositorio de ejemplo con los nombres ingleses y guarda la ventana a 1280 × 800 con `ANTTERM_LANGUAGE=en`. Los recortes miden lo mismo que los españoles: 2000 × 1039, 1506 × 780 y 658 × 1150. Se mira cada imagen: sin texto en español ni cortado.
- [ ] **Step 2: Página inglesa** con `lang="en"` y la tabla «Web». Estilo, icono y script salen de `../`. El enlace para compilar va a `README.md#build-and-run`, y el del paquete, a `README.md#nix-package-and-antos`.
- [ ] **Step 3: Las dos páginas** llevan `hreflang` para `es`, `en` y `x-default` (inglés, como la app), su `canonical` y su `og:locale`. El enlace de idioma va al final de la barra, con `lang` y `hreflang`. En la española, los dos enlaces al README pasan a `blob/master/README.es.md#…`.
- [ ] **Step 4: Script.** Toma el idioma de `document.documentElement.lang` para las dos frases, la fecha y el tamaño. En inglés, «December 27, 2026» y «4.2 MB».
- [ ] **Step 5: Comprobar** en el navegador, sirviendo `web/` en local, las dos páginas a 320, 768 y 1280 puntos: sin desplazamiento horizontal, imágenes cargadas, consola limpia y los enlaces entre idiomas. También sin red hacia GitHub: los botones siguen llevando a la lista de versiones.

### Task 4: GitHub y avisos legales

**Files:** Create `.github/ISSUE_TEMPLATE/{bug,feature}.yml`. Modify `.github/notas-release.md`, `NOTICE`, `Tools/licencias.py`, `Resources/AVISOS-TERCEROS.txt`, `rust/package.nix`, `rust/flake.nix`, `rust/linux/Cargo.toml`.

**Decisión:** un formulario por idioma, no uno mezclado: cada persona lee solo el suyo. Las notas y los avisos legales sí van juntos, porque hay un solo sitio para ellos.

- [ ] **Step 1:** escribir los textos. Los formularios ingleses tienen los mismos `id`, campos obligatorios y etiquetas que los españoles; se comprueba comparando los YAML.
- [ ] **Step 2:** cambiar la introducción en `licencias.py` y ver que `Tools/linux.sh python3 /src/Tools/licencias.py --check` falla. Regenerar el archivo y ver que pasa. Las licencias, de la primera a la última, no cambian.
- [ ] **Step 3:** `actionlint`, y vista previa de las notas con `gh api markdown`, que solo envía ese texto, ya pensado para ser público.

### Task 5: Comprobación entera y salida

- [ ] A la vez: `Tools/test.sh` y `Tools/test-linux.sh`. Después, `Tools/build.sh`, los dos recorridos de Mac y `Tools/test-nix.sh`.
- [ ] `Tools/paquete.sh` en Mac y en Linux: cada paquete lleva los dos ejemplos de configuración, `NOTICE` y los avisos. La firma de Mac es válida.
- [ ] Buscar enlaces rotos y menciones viejas a `config.example`, `README.md` y `fallo.yml` en todo el repositorio.
- [ ] Revisión independiente, una pasada de correcciones y mensaje de commit.
- [ ] Dejar escritos para el usuario los pasos de salida, sin ejecutarlos: cambiar el número de versión, fusionar en `master` y subir la etiqueta seguida. La página puede ir por delante de la descarga mientras GitHub compila.

**Fuera de esta fase:** traducir los nombres `instalar.sh`, `SUMAS-SHA256.txt` y `AVISOS-TERCEROS.txt`, los flujos de GitHub y los documentos internos. La descripción del repositorio en GitHub está vacía; ponerla es cosa del usuario, por ejemplo «Native terminal for macOS and Linux with command cards and a Git panel».
