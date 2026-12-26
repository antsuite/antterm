# Errores con clic: diseño

26 de diciembre de 2026. Aprobado por el usuario: Visual Studio Code en su Mac y la J en Linux. Lo marcado con «(propuesta)» es decisión mía y se puede cambiar.

## Para qué

Ir del fallo de una compilación, una prueba o un linter a la línea exacta del código, sin copiar la ruta ni buscar el archivo.

Es la primera de cinco funciones acordadas: errores con clic, tareas del proyecto, paleta de comandos, servidores en marcha y espacios de trabajo. Cada una lleva su diseño. antFlow se analiza después, aparte.

**Fuera de esta versión:** una lista de problemas aparte, ver el código dentro de antTerm, corregir con IA y archivos de otra máquina (SSH, contenedores).

## Enfoques

- **Reglas por herramienta** (un analizador para tsc, otro para cargo…): más precisas, pero lo que no esté en la lista no funciona.
- **Reconocer rutas y comprobar que el archivo existe:** sirve para casi cualquier herramienta, y la comprobación descarta los falsos. **Elegido (propuesta).**
- **Que cada herramienta emita enlaces** (OSC 8): exacto, pero pocas lo hacen. Los que lleguen con `file://` se aprovechan.

## Qué se reconoce

| Forma | De quién |
|---|---|
| `src/app.ts:42:7`, `./main.go:12:3`, `src/lib.rs:8` | cargo, go, gcc, clang, eslint compacto, vitest, jest, ruff, grep -n |
| `src/app.ts(42,7)` | tsc, MSBuild |
| `File "app.py", line 42` | Python |
| `(/ruta/app.js:42:7)`, `file:///ruta/app.js:42:7` | Node y navegadores |
| Una ruta sola en su línea y debajo `42:7  error …` | eslint |
| Una ruta sin línea | git status, ls: se abre el archivo, pero no cuenta como error |

- Una ruta que ocupa dos filas por el ancho se reconoce entera. Con espacios, solo entre comillas.
- **Desde dónde se busca:** la carpeta en la que se ejecutó ese comando, que cada tarjeta ya guarda. Si no está ahí, se sube carpeta a carpeta hasta la raíz del repositorio, porque cargo y otros escriben rutas desde la raíz del proyecto. Sin tarjetas, la carpeta actual del panel.
- Solo valen archivos normales que existan. Se comprueba fuera del hilo de la interfaz: un disco de red bloqueado no congela la ventana.

## Con el ratón

- Con ⌘ pulsado (Ctrl en Linux), la ruta bajo el puntero se subraya si el archivo existe. Clic la abre. Los enlaces web siguen igual.
- Clic derecho sobre una ruta: «Abrir en el editor», «Copiar ruta» y «Mostrar en Finder» (en Linux, «Abrir carpeta»).
- Funciona también con `command-cards = false` y en el texto recuperado del histórico; en este último se busca desde la carpeta actual.

## Con el teclado

- `next_error` y `previous_error` recorren los errores de la tarjeta seleccionada o, si no hay, de la última que falló. Atajos: ⌘E y ⌘⇧E; en Linux, Ctrl+Mayús+J y Ctrl+Alt+J.
- El elegido se resalta y se desplaza a la vista. Intro lo abre; Escape o escribir quita el resalte y la tecla llega al shell, como en las tarjetas.
- Cada línea del código sale una vez. Se saltan las dependencias (`node_modules`, `site-packages`, `.cargo/registry`, la biblioteca de Go), que aun así admiten clic (propuesta).
- La cabecera de una tarjeta que falló enseña cuántos hay: «Error 1 · 3 ubicaciones».
- Hacen falta tarjetas. Sin errores o en un programa a pantalla completa, la tecla llega al programa.

## El editor

| `editor` | Qué hace |
|---|---|
| `auto` (de serie) | El primero instalado: VS Code, Cursor, Zed, Antigravity, Sublime Text, JetBrains; si no hay, `nvim` o `vim` |
| `code`, `cursor`, `zed`, `subl`, `idea`, `nvim`, `vim`… | Ese, en la línea y la columna |
| Una orden con `{file}`, `{line}` y `{column}` | La que tú escribas |

- Los de terminal se abren en un panel nuevo a la derecha, en la carpeta del comando.
- En este Mac, `auto` elegiría Visual Studio Code. También están Antigravity y Neovim.
- Si falla o no está, antTerm lo dice en el aviso de la ventana, con el nombre del editor.

## Seguridad

- El texto del terminal no es de fiar: puede venir de un `cat` o de un servidor. La orden se ejecuta sin shell, con la ruta absoluta como un argumento suelto. Así un nombre raro ni inyecta órdenes ni pasa por una opción.
- Nunca se abre un archivo con su aplicación predeterminada, que en un `.command` o un `.desktop` sería ejecutarlo.
- No se abre nada sin un clic o Intro, y nada sale a la red.
- Si la tarjeta es de `ssh` o `mosh`, no se ofrecen rutas: las de allí podrían coincidir con archivos de aquí.

## Dónde va cada cosa

- **Motor (Rust):** reconocer rutas, resolverlas, recorrer los errores de una tarjeta, elegir el editor y armar sus argumentos.
- **Apps:** subrayado, clic, menú, resalte y abrir el panel para vim. Igual en Mac y en Linux.

## Cómo se prueba

- **Motor:** salidas reales de tsc, cargo, go, eslint, jest, vitest, pytest y Node; rutas partidas, con acentos, con comillas y al final de una frase; horas (`12:30:45`), direcciones (`localhost:3000`) e IP, que no son rutas; nombres hostiles (`-rf`, `$(x)`, saltos de línea); enlaces simbólicos y archivos borrados; 10.000 líneas sin que se note.
- **Apps:** subrayado, clic, menú, recorrido con teclado y un editor falso que anota sus argumentos. Nunca se abre tu editor real en las pruebas.
- **A mano, con tu permiso:** un clic real en Visual Studio Code.
