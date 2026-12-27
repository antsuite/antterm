# Tareas del proyecto: diseño

El usuario pidió el 26 de diciembre de 2026 esta función, segunda de cinco, y que se hiciera de principio a fin: diseño, plan y construcción. No ha revisado este documento: todo lo que decide es propuesta mía y se puede cambiar.

## Para qué

Ver qué se puede lanzar en el proyecto en el que estás y lanzarlo sin recordar si era `npm run dev` o `pnpm dev`, ni en qué carpeta.

**Fuera de esta versión:** Gradle, Maven, Deno, Poetry y Rake; opción de configuración; una barra o panel permanente; ver qué tareas siguen en marcha (es la función 4, servidores).

## Enfoques

- **De dónde salen:** preguntar a cada herramienta (`just --list`, `make -qp`) o leer los archivos. **Elegido: leerlos.** Preguntar ejecuta código del proyecto solo por abrir la lista, y `make -qp` evalúa sus `$(shell …)`. A cambio, no se ve lo que un archivo incluye de otro.
- **Dónde se ejecutan:** siempre en una pestaña nueva, siempre en el panel actual, o según esté el panel. **Elegido: según esté.** En el panel si su prompt está vacío; si hay algo escrito, un programa en marcha o no se sabe, en una pestaña nueva. Nunca se escribe dentro de un programa ni detrás de algo a medias.
- **Cómo se ejecutan:** como proceso propio o escribiendo el comando en el shell. **Elegido: en el shell.** Queda en su historial, tiene su tarjeta y su aviso, Ctrl+C vuelve al prompt y usa el PATH de siempre (nvm, asdf…).
- **La lista:** panel lateral, menú o ventana con buscador. **Elegida la ventana con buscador**, como la del histórico.

## La lista

⌘R en Mac, Ctrl+Mayús+R en Linux, o Archivo ▸ «Tareas del proyecto…». Acción `show_tasks`.

- Un buscador y debajo las tareas: nombre, detalle (la descripción o, sin ella, lo que ejecuta) y a la derecha su archivo.
- Se busca por palabras en nombre, archivo y detalle, sin distinguir mayúsculas. Primero las que empiezan por lo escrito, luego las que lo llevan en el nombre, luego el resto.
- Sin buscar nada, delante van las lanzadas hace menos tiempo desde que se abrió la app: ⌘R e Intro repite la última.
- Flechas para moverse, Intro o doble clic ejecuta, ⌘Intro (Ctrl+Intro) ejecuta en otra pestaña, Escape vacía el buscador o cierra. Al ejecutar, la ventana se cierra y el teclado vuelve al terminal.
- Abajo se ve el comando exacto que se va a ejecutar.
- Sin tareas: «No hay tareas en esta carpeta» y los archivos que se buscan.
- Se lee en segundo plano cada vez que se abre. La carpeta es la del panel activo.

## Qué se lee

| Archivo | Tareas | Comando |
|---|---|---|
| `package.json` | `scripts`, sin los `preX`/`postX` de otro | `npm`, `pnpm`, `yarn` o `bun` `run X` |
| `Makefile` | Objetivos con nombre propio | `make X` |
| `justfile` | Recetas que no son privadas | `just X` |
| `Taskfile.yml` | Tareas que no son internas | `task X` |
| `Cargo.toml` | build, check, test y run si hay ejecutable | `cargo X` |
| `go.mod` | build, test, vet y run si hay `main.go` | `go X` |
| `Package.swift` | build, test y run si declara `.executableTarget(` | `swift X` |
| `composer.json` | `scripts`, sin los `pre-…`/`post-…` | `composer run X` |

- **Gestor de Node:** el campo `packageManager`; si no, el archivo de bloqueo más cercano hacia arriba; si no, npm.
- **Carpetas:** la actual, las de encima hasta la raíz del repositorio y las que cuelgan directamente de la actual (no las ocultas ni `node_modules`, `target`, `vendor`, `dist`, `build`; 200 como mucho). Fuera de un repositorio se sube hasta la carpeta personal, sin contarla. En ese orden se enseñan.
- Una tarea de otra carpeta usa la opción de su herramienta (`npm --prefix`, `make -C`…) con la ruta relativa: el shell no cambia de sitio.
- **Make:** fuera los que empiezan por punto, llevan `%` o `$`, o son archivos (con `/` o punto) salvo que estén en `.PHONY`. Descripción: `## texto` en la línea o el comentario de encima.
- **Just:** una receta con parámetros obligatorios se escribe sin ejecutar, con un espacio detrás, para completarla. Se distingue con «…» tras el nombre.
- Archivos de más de 1 MB, que no son normales o que no se entienden: se saltan. 500 tareas como mucho.

## Seguridad

- Abrir la lista no ejecuta nada.
- Un nombre es texto del proyecto, que puede venir de un repositorio ajeno: va entre comillas si lleva algo que no sea letras, cifras o `_-./:@+,`. Con caracteres de control, barra invertida o un guion delante, no se ofrece.
- El comando que se ejecutará está siempre a la vista.

## Escribir en el shell

- **En el panel:** se comprueba el prompt y se prepara el texto con el mismo cerrojo, como «Repetir».
- **En una pestaña nueva:** hay que esperar al shell. Con tarjetas, a que su prompt esté vacío; si hay prompt pero no se reconoce como vacío, al segundo de silencio se escribe sin ejecutar. Sin prompt no se escribe nada: puede estar preguntando algo. Sin tarjetas, a que el shell edite una línea (pegado delimitado) y lleve 0,3 s callado; si no lo anuncia, como el bash de macOS, o es fish, cuyo `read` anuncia lo mismo que su prompt, no se escribe: una pregunta de una tecla se quedaría con la primera letra. Se desiste al minuto.
- Si el arranque del shell va a otra carpeta, el comando lleva delante `cd <carpeta> &&`.
- Si el usuario ejecuta algo antes, o lo deja escrito en el prompt, lo suyo manda y la tarea no se lanza.
