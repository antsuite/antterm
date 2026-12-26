# Histórico de pestañas

Estado: aprobado en conversación · 2026-12-26. Lo marcado con «(propuesta)» se decidió al escribirlo.

## Intención

Que cerrar antTerm o una pestaña por error no cueste el trabajo que había en ella: un histórico del último mes, como el de un navegador, del que se vuelve a abrir la pestaña con lo que se veía.

**Objetivos:** reabrir la última pestaña cerrada; ver, buscar y reabrir las del último mes; recuperar las que había al cerrar la app; lo mismo en macOS y Linux.

**Fuera de esta versión:** revivir programas en marcha, un histórico de comandos sueltos, cifrado, sincronizar entre equipos.

**Sería un fracaso si** se pierde lo guardado tras un cuelgue, si el terminal va más lento, si se ejecuta algo solo al reabrir o si queda en disco algo que el usuario borró.

## Enfoques

| Enfoque | A cambio | Resultado |
|---|---|---|
| **Histórico por pestañas, con buscador dentro del contenido** | Un comando suelto se encuentra buscando, no en una lista propia | **Aprobado** |
| Histórico de comandos sueltos de todas las pestañas | Peor para retomar un trabajo | Descartado por el usuario |

Para guardar el contenido: **texto con sus códigos de color**, que se vuelve a leer con el analizador del terminal. Se adapta a otro ancho y sirve entre versiones. Se descartó volcar la memoria del terminal, que se rompería con cada cambio del motor.

## Qué ve el usuario

```text
┌ Histórico ──────────────────────────────────────────────┐
│ 🔍 Buscar en nombres, carpetas y contenido              │
├───────────────────────┬─────────────────────────────────┤
│ HOY                   │ ~/tienda $ npm test             │
│ ▌ servidor     15:40  │  ✓ 42 pruebas                   │
│   ~/tienda · npm test │ ~/tienda $ git push             │
│   api          11:02  │  …                              │
│ AYER                  │                                 │
│   ~/descargas  18:20  │                                 │
├───────────────────────┴─────────────────────────────────┤
│ Vaciar histórico…                     Borrar   Reabrir  │
└─────────────────────────────────────────────────────────┘
```

- **Reabrir la última:** ⌘⇧T, o Ctrl+Mayús+Z en Linux, donde Ctrl+Mayús+T ya abre una pestaña. Repetido, sigue hacia atrás. Si lo último fue cerrar una ventana, vuelven juntas todas sus pestañas (propuesta).
- **Ver el histórico:** ⌘Y, o Ctrl+Mayús+H en Linux. Lista por días, la más reciente primero, con nombre, color, carpeta, hora y último comando; al lado, vista previa con colores. Doble clic, Intro o «Reabrir» la abre en la ventana actual.
- **Buscador:** nombre, carpeta, comandos y contenido, sin distinguir mayúsculas. Muestra la línea encontrada.
- **Al reabrir** vuelven nombre, color, si estaba fijada, divisiones y contenido. Debajo, una línea tenue «Sesión anterior · 26 dic 2026, 15:40» y un shell nuevo en su carpeta. No se ejecuta nada.
- **Contenido anterior:** se ve como texto normal, sin los marcos ni los botones de las tarjetas (propuesta).
- **Al abrir antTerm:** arranca como hoy. Si la última vez quedaron pestañas, un aviso de una línea ofrece «Reabrir las 4 pestañas de la última vez». Se va al usarlo, con × o al ejecutar el primer comando, y la opción sigue en el menú (propuesta).
- **Las fijadas** vuelven solas, como hoy, ahora con su contenido y divisiones.

## Qué se guarda

- Toda pestaña en la que se haya ejecutado algo; las que no se usaron no entran (propuesta).
- Hasta 10.000 líneas y 4 MB por panel, lo más reciente. Con `vim` u otro programa a pantalla completa, lo que había debajo.
- Un panel de una división cerrado aparte entra como pestaña propia (propuesta).
- **Cuándo:** 10 segundos después de un cambio, y al cerrar. Si el panel es grande y no para de escribir, más espaciado: como mucho 50 KB por segundo de media (propuesta). Un cuelgue pierde solo lo último.
- Al reabrir, la pestaña sigue siendo la misma entrada: sale del histórico y vuelve al cerrarla, sin duplicados (propuesta).
- **Límites:** 30 días desde que se cerró y 500 MB en total; se borra lo más antiguo. Nunca una pestaña abierta.

## Privacidad

- En `~/.local/state/antterm/history` (o `$XDG_STATE_HOME/antterm/history`), legible solo por el usuario y **sin cifrar**. Incluye lo que salga en pantalla, también claves. El README lo dice.
- ⌘K borra lo guardado de ese panel al momento. También se puede borrar una entrada o vaciar todo, con confirmación.
- `tab-history = false` deja de guardar y borra lo guardado de las pestañas abiertas. Lo ya cerrado sigue hasta vaciarlo o caducar.

## Configuración

| Clave | Por defecto | Valores |
|---|---|---|
| `tab-history` | `true` | `true`, `false` |
| `tab-history-days` | 30 | 1 a 365 |
| `tab-history-size` | 500 (MB) | 10 a 10000 |

Acciones: `reopen_tab`, `reopen_session`, `show_history`.

## Errores

- Si no se puede guardar (disco lleno, sin permiso), se avisa una vez y el terminal sigue.
- Una entrada dañada no se muestra ni impide ver las demás.
- Si su carpeta ya no existe, se abre como las fijadas: en `working-directory` o en la personal.
- Si algo falla al reabrir, la entrada sigue en el histórico.
- Con dos copias de la app abiertas, ninguna trata como cerradas las pestañas de la otra.

## A cargo de quien lo construya

Medidas y tipografía, dentro del estilo actual. Toda la ventana debe poder usarse con el teclado y tener nombres para el lector de pantalla.
