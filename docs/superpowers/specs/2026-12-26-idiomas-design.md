# Idiomas: diseño

El 26 de diciembre de 2026 el usuario pidió que antTerm se use en varios idiomas, empezando por español e inglés, y aprobó el catálogo único en el motor y las cuatro fases. Lo marcado con «(propuesta)» no se habló antes: es decisión mía y se puede cambiar.

## Para qué

Que quien no lee español pueda usar antTerm, y que añadir otro idioma sea traducir un archivo, no tocar el código.

**Hoy:** todos los textos están en español dentro del código: unos 300 en Mac, 295 en Linux y 60 en el motor. Sin repetir son unos 440; unos 206 son idénticos en Mac y Linux.

**Fuera de esta versión:** más idiomas, idiomas de derecha a izquierda, cambiar el idioma sin reiniciar y un selector en el menú.

**No se traducen:** claves de configuración, nombres de acciones, opciones de la línea de comandos, términos de Git (commit, push, stash, rebase…), lo que responden Git y otros programas, ni los comentarios y documentos internos del repositorio.

## Enfoques

- **Catálogo único en el motor. Elegido por el usuario.** Cada frase se traduce una vez para Mac y Linux, sin dependencias nuevas. A cambio, hay que construir la parte de variables y plurales.
- **Sistema de cada plataforma** (`.strings` y gettext). Es lo habitual, pero duplica unas 200 frases y deja fuera las del motor.
- **Biblioteca Fluent.** Resuelve plurales complejos, pero añade dependencias que dos idiomas no justifican.

## Qué idioma se usa

Opción nueva `language = auto | es | en`; por defecto, `auto`.

1. Manda la variable `ANTTERM_LANGUAGE` si vale `es` o `en`. Es para las pruebas (propuesta).
2. Después, `language` en la configuración, si no es `auto`.
3. Con `auto`, la primera lengua del sistema que esté disponible, en el orden de preferencia del usuario. Solo cuenta la lengua: `es_CO` y `es-419` son español.
4. Si ninguna está disponible, inglés.

- **En Mac** la lista sale de `Locale.preferredLanguages`, porque una app abierta desde Finder no recibe `LANG`. La interfaz se la pasa al motor. Así también vale el idioma por app de Ajustes del Sistema.
- **En Linux** se mira primero `LC_ALL`, si no `LC_MESSAGES`, si no `LANG`: la primera que no esté vacía. Si es `C` o `POSIX`, inglés. Si no, `LANGUAGE` (lista separada por `:`) va delante de ella.
- El idioma se fija una vez, al arrancar, antes de crear ventanas y de interpretar la configuración, porque sus errores también se traducen. Para eso se lee antes solo la línea `language`; si se repite, vale la última.
- Un valor desconocido cuenta como `auto` y sale entre los errores de configuración.
- Al recargar la configuración, un cambio de `language` no hace nada hasta reiniciar.
- `--help` y los errores de la línea de comandos siguen las mismas reglas; en Mac, después de atender `--config`.

## El catálogo

Un archivo por idioma en `rust/core/locales/`: `es.txt` y `en.txt`, incluidos en el binario (propuesta de formato):

```
# Contexto para quien traduce
tabs.close = Cerrar pestaña
tabs.close_group.one = ¿Cerrar la pestaña de «{name}»?
tabs.close_group.other = ¿Cerrar las {n} pestañas de «{name}»?
```

- Las claves van en inglés y por zonas: `tabs.`, `git.`, `history.`, `tasks.`, `cards.`, `config.`, `menu.`, `cli.`, `common.`
- Las variables llevan nombre, para poder cambiar el orden. `{{` y `}}` son llaves literales y `\n`, un salto de línea. El valor de una variable se inserta tal cual, aunque lleve llaves.
- **Plurales:** la variable `n` elige la forma. En español e inglés, `one` para 1 y `other` para el resto. Cada idioma declara su regla en el motor.
- Si dos frases iguales en español pueden ser distintas en inglés, tienen claves distintas.
- No se montan frases uniendo trozos traducidos: la frase completa es una clave.
- Si falta una clave al ejecutar, sale el texto en inglés; si tampoco está, la propia clave. Nunca se cierra la app.

**Uso:** Rust lo pide con una función del motor; Swift, con una función corta que pasa por el puente que ya existe. Las etiquetas que Swift repite del motor, como «terminó» o los colores, pasan a salir de la misma clave.

**Textos ingleses:** ortografía de Estados Unidos, mayúscula solo en la primera palabra, también en los menús de Mac, y comillas “ ” en lugar de « » (propuesta).

## Fechas, números y datos

- **Fechas del histórico:** el orden sale del catálogo. «lunes 21 dic» en español, «Monday, Dec 21» en inglés. La hora sigue en 24 horas en ambos (propuesta).
- **Antigüedad de los commits:** en Mac, el formateador del sistema con el idioma elegido, en vez de español fijo. En Linux, el catálogo con plurales.
- **Decimales:** «1,5 s» y «1.5 s».
- **Tarjetas:** los botones no pueden moverse ni tapar el resultado. Los anchos se calculan hoy para el español; una prueba comprueba que las etiquetas de cada idioma caben.
- **Lo guardado no cambia:** un grupo llamado «Grupo 2» y las notas «Sesión anterior» que ya estén en el histórico se quedan como estaban. Los colores se guardan por su identificador, que ya está en inglés.
- **Shell:** elegir idioma en antTerm no cambia `LANG` ni ninguna otra variable de lo que se ejecuta dentro. `ANTTERM_LANGUAGE` no se pasa al shell. En Mac, `LANG` se deduce hoy de `Locale.current`, que cambia con el idioma de la app (comprobado): pasa a salir del ajuste regional del sistema (`AppleLocale`), con la misma comprobación y el mismo `en_US.UTF-8` de reserva que ahora.
- **Git:** lo que antTerm lee para interpretarlo ya se pide en inglés (`LC_ALL=C`). Las acciones del usuario (commit, push, merge…) responden en el idioma del sistema y sus errores se muestran tal cual. Se deja así: forzar otro idioma cambiaría también el entorno de los hooks. Si el idioma elegido no es el del sistema, un error de Git puede salir en el otro (propuesta).

## Lo que pone el sistema

- **Mac:** el paquete declara español e inglés, con inglés como idioma de reserva. Si `language` obliga a un idioma distinto al del sistema, se le indica a macOS en memoria antes de crear la aplicación, después de leer las lenguas del sistema. No se guarda nada en las preferencias, así que no pisa Ajustes del Sistema. Probado con un programa mínimo: el paquete toma el idioma indicado. Falta verlo en los menús y paneles de macOS, al empezar la fase 2.
- **Linux:** los pocos textos propios de GTK siguen el idioma del sistema aunque se elija otro en antTerm. Cambiarlo obligaría a tocar variables que hereda el shell (propuesta).

## Fases

Cada fase deja la app funcionando y sus pruebas en verde. **Hasta terminar la 3, `auto` significa español**: así no se mezclan idiomas si se publica una versión entre medias. `language = en` sirve mientras tanto para probar. El último paso de la fase 3 activa la detección en ambas plataformas.

1. **Motor:** catálogo, detección, opción `language` (también en los archivos de ejemplo), puente con Swift y textos del motor, con fechas, plurales y decimales.
2. **Mac:** todos sus textos, incluidos accesibilidad, ayudas al pasar el ratón, `--help` y diálogos del sistema.
3. **Linux:** lo mismo, reutilizando claves, y el archivo `.desktop` con sus textos en ambos idiomas. También los instaladores (`linux/instalar.sh` y `linux/install.sh`), que llevan sus propios textos porque se ejecutan sin el motor: español si el sistema está en español; si no, inglés. `instalar.sh` conserva el nombre y `--quitar`, y gana `--uninstall` (propuesta).
4. **Fuera de la app** (propuesta de detalle):
   - Configuración de ejemplo en inglés. Al crear el archivo se usa la del idioma activo; los existentes no se tocan.
   - Web en inglés en `web/en/`, con enlace entre idiomas y sin redirección automática. Las capturas se rehacen en inglés.
   - `README.md` en inglés y el actual como `README.es.md`, enlazados entre sí.
   - Notas de versión, formularios de GitHub, `NOTICE` y la introducción de los avisos de terceros en ambos idiomas.

La versión en inglés se anuncia cuando termine la fase 4; las fases 1 a 3 pueden publicarse antes.

## Pruebas

- **Catálogos:** mismas claves en todos los idiomas, mismas variables en cada una, plurales completos y ninguna clave repetida o vacía.
- **Código:** toda clave usada en Rust o Swift existe y ninguna sobra. Las claves se escriben enteras en el código, no se construyen.
- **Detección:** tabla de casos con regiones, listas de preferencia, `C`, valores desconocidos y sin nada definido. En Mac, además, que `LANG` del shell no cambia al forzar un idioma.
- **Formato:** 0, 1 y varios; fechas y decimales en ambos idiomas; valores con llaves.
- **Las pruebas actuales siguen en español,** con el idioma fijado. La de teclado y ratón de Linux también, porque pulsa en posiciones que dependen del ancho de los menús.
- **En inglés:** la prueba interna de cada app gana un recorrido corto que abre las ventanas, los menús y el panel Git, guarda capturas y falla si encuentra una clave sin traducir o un texto del catálogo español que en inglés sea distinto.
- **Repaso a mano** de esas capturas, para ver textos cortados o traducciones raras.

## Decide quien lo construya

Nombres de funciones y claves, la división en archivos y cómo se guarda el catálogo en memoria. La traducción inglesa la escribe Claude y la revisa el usuario en las capturas y en `en.txt`.
