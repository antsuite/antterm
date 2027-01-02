# Distribución de antTerm

La fuente de versiones es GitHub Releases. Los canales se generan a partir de
etiquetas `vX.Y.Z` publicadas. La marca de versión preliminar de GitHub decide
si una versión pertenece a `preview` o a `stable`. Se ignoran los borradores.
Para cada canal se elige el número más alto. Si falta un paquete, su URL no
coincide o GitHub no ofrece su SHA-256, se detiene la generación.

## GitHub Pages

El flujo Página regenera los canales al actualizar la web, tras completar el
flujo Versión o al publicar una release a mano. También se puede ejecutar
desde Actions. Antes de distribuir la primera app con el aviso, comprueba
que [preview.txt](https://antsuite.github.io/antterm/updates/preview.txt)
responde con el número de versión publicado.

- `updates/preview.json` y `updates/stable.json` contienen versión, enlace a
  las notas, URL y suma de cada paquete. Un canal vacío devuelve JSON `null`.
- El archivo de texto de cada canal existe solo si hay una versión disponible.
  La consulta manual de la app utiliza `preview.txt` y compara tres números.
  Al pasar a estable habrá que cambiar explícitamente el canal de la app.
- La consulta tiene un límite de diez segundos. Solo se abre el enlace de
  GitHub si el usuario lo elige. No descarga ni ejecuta actualizaciones.

Para reproducir la generación sin desplegar la web, desde la raíz del proyecto:

```sh
python3 -B Tools/test_distribution.py
gh api --paginate --slurp repos/antsuite/antterm/releases |
  python3 Tools/distribution.py --updates build/updates
```

## Homebrew

Ejecuta `Tools/prepare-tap.sh` con GitHub CLI y Ruby disponibles. Prepara
`build/homebrew-tap/` para el repositorio independiente `antsuite/homebrew-tap`.
El script solo prepara archivos locales. Incluye el cask, el generador y el
flujo que consulta las releases cada seis horas o al ejecutarlo manualmente.
El flujo utiliza el token del propio tap. Si cambia el generador, vuelve a
copiarlo al tap. El primer lanzamiento estable pasa a ser el canal del cask.

El cask selecciona el ZIP según el procesador. Requiere macOS 14 o posterior.
La instalación con Homebrew conserva las comprobaciones de seguridad de macOS.
La versión 0.3.0 aún no está notarizada.
