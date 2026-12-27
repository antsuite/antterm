# Página y releases: diseño

Aprobado por el usuario el 2026-12-26.

## Para qué

Que otros desarrolladores puedan descargar antTerm, probarlo y contar qué falla, sin compilar nada.

## Alternativas

- **Compilar en el Mac del usuario y subir a mano.** Sin configuración, pero solo sale Apple Silicon y hay que repetirlo en cada versión.
- **GitHub Actions al subir una etiqueta. Elegida.** Cuatro plataformas, siempre igual, con las pruebas por delante.

## Releases

- `git push` de una etiqueta `v*` ejecuta las pruebas, compila y publica una versión preliminar. Sin pruebas en verde no se publica.
- La etiqueta debe coincidir con la versión de `rust/Cargo.toml`, `rust/ffi/Cargo.toml` e `Info.plist`.
- También se puede lanzar a mano, sin etiqueta: hace todo menos publicar y deja los paquetes en la ejecución.

| Archivo | Se compila en |
|---|---|
| `antTerm-X-macos-arm64.zip` | macOS 26, Apple Silicon |
| `antTerm-X-macos-x86_64.zip` | macOS 26, Intel |
| `antTerm-X-linux-x86_64.tar.gz` | Ubuntu 24.04 (glibc 2.39, GTK 4.14) |
| `antTerm-X-linux-arm64.tar.gz` | Ubuntu 24.04 ARM |
| `SUMAS-SHA256.txt` | |

- Todos llevan `LICENSE`, `NOTICE` y los avisos de terceros.
- El de Linux trae `instalar.sh`, que copia a `~/.local` sin pedir permisos de administrador.
- Los binarios de Linux se compilan en Ubuntu 24.04 porque su glibc es la más antigua de las que traen GTK 4.12: también valen para Debian 13 y Fedora actuales.

## Firma en macOS

No hay certificado de Apple: la firma es ad hoc y Gatekeeper bloquea la primera apertura. La página y las notas explican «Abrir igualmente». No se propone quitar la cuarentena desde el terminal ni desactivar Gatekeeper.

## Página

- En `web/`, HTML y CSS sin dependencias ni compilación. No va en `docs/` porque se publicarían los diseños internos.
- Contenido: descargas, qué hace, cómo instalar, qué conviene probar y cómo informar. Los límites se dicen, no se esconden.
- Las descargas se leen de la API pública de GitHub; sin JavaScript, o si falla, llevan a la lista de releases.
- Sin analítica, cookies ni fuentes externas.

## Comentarios

Formulario de GitHub con sistema, versión, shell, pasos y qué pasó. Avisa de que es público y de que se revisen las capturas.

## Fuera

Notarización, Homebrew, AppImage, Flatpak, actualizaciones automáticas y versión en inglés.
