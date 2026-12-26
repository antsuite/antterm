# Avisos al terminar un comando

Estado: aprobado en conversación · 2026-12-26. Lo marcado con «(propuesta)» se decidió al escribirlo.

## Intención

Lanzar algo largo, irse a otra cosa y enterarse de que acabó, y de si falló, sin volver a mirar cada rato.

**Objetivos:** aviso del sistema al acabar un comando largo que no se está mirando; marca en la pestaña por si se pierde; avisos que pidan los programas; lo mismo en macOS y Linux.

**Fuera de esta versión:** avisos por SSH o tmux de comandos sueltos, historial de avisos, acciones dentro del aviso (repetir, copiar), envío al móvil, OSC 99 de Kitty.

**Sería un fracaso si** avisa de lo que se está mirando, si un programa puede llenar el sistema de avisos o si se pierde un aviso sin dejar rastro.

## Enfoques

| Enfoque | A cambio | Resultado |
|---|---|---|
| **Aviso del sistema y marca en la pestaña** | macOS pide permiso | **Aprobado** |
| Solo la marca en la pestaña | No se ve desde otra app, que es el caso principal | Descartado |

## Qué ve el usuario

```text
┌──────────────────────────────────┐    ┌ api ┬ web ✓ ┬ pruebas ✗ ┐
│ ✗ cargo build                    │
│ Falló (101) · 48 s · api · ~/api │
└──────────────────────────────────┘
```

- **Cuándo:** el comando duró 10 segundos o más y su pestaña no se está mirando. Se está mirando si antTerm es la app activa, su ventana es la activa y la pestaña es la elegida; en una división cuentan todos sus paneles (propuesta).
- **Qué dice:** título, «✓» o «✗» y la primera línea del comando, hasta 80 caracteres; debajo, el resultado, la duración, la pestaña si tiene nombre, y la carpeta. Si no se conoce el comando, «Comando».
- **Duración:** «48 s», «2 min 14 s», «1 h 5 min».
- **Sin aviso:** lo cortado con Ctrl+C (código 130).
- **Al pulsarlo:** lleva a esa ventana, pestaña y panel. Si ya no existe, solo trae antTerm al frente.
- **Marca en la pestaña:** ✓ verde, ✗ roja o ● azul si lo pidió un programa. No depende solo del color, y el lector de pantalla la lee. Desaparece al mirar la pestaña, y con ella el aviso. Con una sola pestaña y la barra oculta no se muestra la barra por esto (propuesta).
- **Un aviso por panel:** el nuevo sustituye al anterior (propuesta). Sin sonido (propuesta).

## Avisos que piden los programas

- `OSC 9 ; texto` y `OSC 777 ; notify ; título ; texto`, con la misma regla de no avisar si se está mirando.
- `OSC 9` seguido de un número del 1 al 12 es de ConEmu (barras de progreso y similares): se ignora.
- Se quitan los caracteres de control. Título hasta 100 caracteres y texto hasta 500. Sin título, el nombre de la pestaña.
- **Límite:** uno cada 5 segundos por panel. Lo que llegue antes no se pierde: se enseña el último al cumplirse el plazo (propuesta).

## Opciones

| Clave | Por defecto | Valores |
|---|---|---|
| `command-notifications` | `true` | `true`, `false` |
| `command-notifications-after` | `10` | segundos, de 1 a 86400 |
| `program-notifications` | `true` | `true`, `false` |

Con las dos en `false` tampoco hay marcas.

## Permisos y límites

- **macOS** pide permiso la primera vez que haya algo que avisar. Si se niega, queda la marca y no se insiste. Comprobado el 2026-12-26 con una app de prueba: con firma local funciona y el permiso sobrevive a recompilar, pero no desde una carpeta temporal.
- **Linux** los envía por D-Bus con `GNotification`; GNOME exige tener instalado el archivo `.desktop`. Sin servicio de avisos queda la marca.
- Sin tarjetas no se sabe cuándo acaba un comando. Ahí solo funcionan los que piden los programas.
- El comando puede verse en la pantalla bloqueada, según los ajustes del sistema. El README lo dice.
