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

El tap se publica en `Casks/antterm.rb` de este repositorio. Las instrucciones
de instalación están en el README. El flujo Actualizar antTerm compara el cask
con las versiones publicadas cada seis horas y tras el flujo Versión. Se puede
ejecutar a mano. Solo confirma cambios si cambia el cask. Sigue las versiones
preliminares hasta que exista una estable.

`Tools/prepare-tap.sh` sigue disponible para crear un tap independiente en el futuro.
No hace falta ejecutarlo para actualizar el tap actual.

## Instaladores

`Tools/paquete.sh` genera ZIP y DMG en macOS. En Linux genera TAR.GZ y, si
está disponible dpkg-deb, un DEB. En ambos casos se guarda el resultado en
`dist/` salvo que se indique otro directorio con `ANT_OUT`. El flujo de
publicación requiere los ocho archivos, dos por plataforma y arquitectura.

Abre el DMG y arrastra antTerm a Aplicaciones. En Debian 13 o Ubuntu 24.04,
instala el DEB descargado con `sudo apt install ./antTerm-0.4.0-linux-x86_64.deb`
(cambia x86_64 por arm64 cuando corresponda). Este paquete no añade un
repositorio APT. Para actualizarlo, instala el nuevo archivo del mismo modo.
Evita mantener otra copia en ~/.local/bin, que puede tener prioridad en el PATH.
