# Grupos de pestañas, rama a la vista e iconos: diseño

Decidido con el usuario el 26 de diciembre de 2026. Lo marcado con «(propuesta)» es decisión mía y se puede cambiar.

## Para qué

Trabajar en varios proyectos a la vez y saber de un vistazo qué pestaña es de cuál y en qué rama está, como en la captura de Warp que mandó. Y que el tema agnoster de oh my zsh se vea bien.

**Fuera de esta versión:** buscador de pestañas y atajos ⌘1, ⌘2 a la vista (están en su captura, pero no los pidió), color de grupo y grupos entre ventanas.

## Enfoques

- **Quién forma los grupos:** a mano, solos por repositorio, o las dos cosas con una opción. **Elegido por el usuario: las dos.**
- **Cómo se guarda un grupo a mano:** como objeto con identificador propio, o como un nombre en cada pestaña. **Elegido (propuesta): el nombre.** Un grupo existe mientras alguna pestaña lo lleve: no hay grupos vacíos ni datos que se contradigan. A cambio, dos grupos de la misma ventana no pueden llamarse igual.
- **Iconos:** pedir que se instale otra fuente, o que la app los resuelva. **Elegido: que los resuelva.** El usuario ya tiene una fuente válida y la app la descartaba.

## Opciones

| Clave | De serie | Valores |
|---|---|---|
| `tab-groups` | `manual` | `manual`: los creas tú. `repository`: uno por repositorio, solos |

También en el menú Visualización ▸ Pestañas, que la escribe en la configuración como `tab-position`. Cambiar de modo reordena al momento. Los grupos a mano no se pierden al pasar a `repository`: vuelven al regresar, aunque el orden de las pestañas puede haber cambiado.

## Grupos

**Comunes a los dos modos**
- Las pestañas de un grupo van siempre juntas. Orden: fijadas sin grupo, sueltas y después los grupos, según su primera pestaña. Dentro de cada grupo, las fijadas primero (propuesta).
- «FIJADAS» queda como cabecera de las fijadas sin grupo. Una fijada con grupo se queda en su grupo, con su chincheta.
- La cabecera muestra el nombre y se pliega con un clic. Plegado, enseña cuántas pestañas esconde y la marca de aviso más grave: ✗, luego ●, luego ✓.
- La pestaña elegida se ve aunque su grupo esté plegado. Los atajos de pestañas siguen el orden visible e incluyen las escondidas, que aparecen al elegirlas (propuesta).
- Con la barra arriba, la cabecera es una etiqueta delante de sus pestañas y funciona igual.

**A mano**
- Clic derecho en la pestaña ▸ «Mover a grupo» ▸ uno existente, «Nuevo grupo…» o «Sacar del grupo». «Nuevo grupo…» lo crea y deja el nombre listo para escribir.
- Soltar una pestaña en el centro de otra las agrupa, con el nombre listo para escribir, o la mete en el grupo de la otra; en un borde, solo ordena. Nada se mueve hasta soltar: se resalta la de destino o se dibuja una línea. Fuera de los grupos, la saca. Arrastrar la cabecera mueve el grupo entero.
- Clic derecho en la cabecera: renombrar, deshacer el grupo (las pestañas quedan sueltas) y cerrar sus pestañas, con las confirmaciones de siempre. Doble clic en la cabecera también renombra.
- Ponerle a un grupo el nombre de otro los une. El nombre se limpia como el de las pestañas; vacío, se queda el anterior.
- Una pestaña nueva nace en el grupo de la actual.

**Por repositorio**
- Cuenta el repositorio del panel activo. Los worktrees van con su repositorio principal; los submódulos, aparte.
- El nombre es el de la carpeta. Si hay dos iguales, con la carpeta que la contiene: «api · waggi».
- Fuera de un repositorio, la pestaña queda suelta. Al hacer `cd` a otro proyecto cambia de grupo, pero nunca durante un arrastre o mientras se escribe un nombre.
- No se renombran ni se deshacen, y arrastrar solo ordena dentro del grupo. Mover la cabecera, plegar y cerrar sus pestañas, sí.

**Acciones para atajos,** sin tecla de serie: `new_tab_group`, `ungroup_tab` y `toggle_tab_group`. Las dos primeras no hacen nada en modo `repository`.

## Rama en la pestaña

- En vertical, cada pestaña tiene dos líneas y mide 44 puntos: título, y debajo el icono de rama con la rama del panel activo. Con HEAD suelto, los 7 primeros caracteres del commit. Sin repositorio, la carpeta abreviada con `~`, sin icono.
- Si es larga, se recorta por el medio. Completa, al pasar el ratón y para el lector de pantalla.
- Arriba no cabe: sale solo al pasar el ratón.
- Se actualiza al cambiar de carpeta, al acabar un comando y cada 3 segundos con la ventana activa, también en pestañas ocultas. Se leen los archivos de Git sin ejecutar `git`, fuera del hilo de la interfaz. Con un disco que no responde se queda el último dato, y nunca hay más de una lectura en marcha por pestaña.
- El color tiñe el fondo de la pestaña, más intenso en la elegida, en vez de la franja (propuesta). El texto mantiene un contraste de 4,5:1 en los dos temas.

## Lo que se recuerda

- Las fijadas guardan su grupo y si estaba plegado. El archivo de estado actual se sigue leyendo. Una versión anterior de antTerm no entendería las fijadas con grupo.
- El histórico guarda el grupo a mano: al reabrir, la pestaña vuelve al suyo o lo crea de nuevo.

## Iconos

**Causa, comprobada:** `font-family = Fira Code Light` es el nombre de un peso, no de la familia. La app lo daba por no instalado y usaba la fuente del sistema sin decirlo. Esa no tiene el símbolo de rama (U+E0A0).

- **Nombres con peso:** «Fira Code Light» usa la familia «Fira Code» con ese peso. La negrita sigue siendo negrita.
- **Fuente que no existe:** se usa la de serie y se avisa junto a los errores de configuración, en Mac y Linux.
- **Símbolo de rama** (U+E0A0): lo dibuja la app, como ya hace con las flechas U+E0B0–E0B3. Sale con cualquier fuente.
- **Demás iconos de uso privado:** si la fuente elegida no los tiene, se toman de una Nerd Font instalada: primero «Symbols Nerd Font Mono», luego las «Mono» y luego el resto. Sin ninguna, sigue saliendo el cuadro. La app no incluye ni descarga fuentes.
- Los iconos más anchos que su celda se reducen para no pisar al siguiente, como ocurre hoy.

## Cómo se comprueba

- **Motor:** orden de los grupos en los dos modos, nombres repetidos, worktrees, submódulos, guardado y lectura de archivos antiguos.
- **Apps:** crear, renombrar, unir, plegar, arrastrar, deshacer y cerrar; cambio de modo; rama tras `cd` y `git switch`; aviso en un grupo plegado; reabrir desde el histórico.
- **Iconos:** los de agnoster dibujados con «Fira Code Light», «Menlo» y una fuente inexistente, sin que ninguno salga vacío ni como cuadro. Las pruebas no dependen de que haya una Nerd Font: esa parte se comprueba solo si está.
- Capturas en claro y oscuro, con la barra a los lados y arriba. El prompt real de agnoster lo mira el usuario.
