# Winamp Player — Rust

Reproductor de música de escritorio moderno inspirado en Winamp, escrito en Rust
con [egui/eframe](https://github.com/emilk/egui), [rodio](https://github.com/rodio/rodio)
(y [symphonia](https://github.com/pdeljanov/Symphonia) propio para decodificar).

![skins](https://img.shields.io/badge/skins-4_embebidos_%2B_personalizados-8bc34a)
![tests](https://img.shields.io/badge/tests-57_passed-brightgreen)

## Características

- ▶️ Reproducción de MP3, FLAC, OGG/OGA, WAV, M4A, OPUS y AAC.
- 📜 Lista de reproducción con búsqueda, reordenación y borrado por pista.
- 🔀 Modo aleatorio y modos de repetición (no / todo / una).
- 🎨 Sistema de **skins** con 4 temas embebidos (Midnight, Neon, Sunset, Arctic)
  y carga de skins personalizados en JSON desde el directorio de datos del usuario.
- 📌 Opción "siempre encima": el botón 📌 activa/desactiva que la ventana flote
  sobre las demás. El reproductor **siempre arranca sin fijarla** (el usuario la
  activa cuando quiera). Cuando hay XWayland disponible el reproductor usa el
  backend X11, donde el nivel de ventana sí se aplica en caliente; solo bajo Wayland
  nativo puro (sin XWayland) el compositor impide fijar la ventana.
- 🪟 Ventana de tamaño fijo: sin maximizar ni redimensionar a mano.
- 📊 Visualizador de espectro con degradado de acentos del skin.
- 💾 Persistencia de configuración: skin, volumen, shuffle/repeat, visibilidad de la
  lista, modo minimalista y pistas abiertas.
- 🎵 Lista de reproducción colapsable: botón 🎵 en la barra superior o los botones
  ⏫/⏬ en la cabecera de la lista; al colapsar la lista la ventana se reduce a modo
  compacto (440×420) para ocupar menos. Al arrancar se restaura el estado guardado.
  (El cambio de tamaño automático es fiable en X11/XWayland; en Wayland nativo puro
  depende del compositor.)
- ▣ Modo minimalista: el botón ▣ de la barra superior reduce la ventana a una sola
  barra horizontal (360×40) con los controles de transporte y el título de la pista
  actual (se trunca con "…" y muestra el texto completo al pasar el cursor). Se
  sale con el mismo botón ▣ y el estado se recuerda entre sesiones.
- 🏷️ Lectura de metadatos (título, artista, álbum, duración) con lofty.

## Ejecutar

```sh
cargo run --release
```

## Compilación y CI

El proyecto compila en Linux y Windows sin cambios. El workflow
`.github/workflows/build.yml` genera binarios de release para ambas
plataformas (el `.exe` de Windows lleva el ícono incrustado). Se activa al
empujar una etiqueta de versión y publica un GitHub Release con los binarios:

```sh
git tag v0.1.0
git push origin v0.1.0
```

También puede ejecutarse a mano desde la pestaña *Actions* (botón
*Run workflow*), en cuyo caso los binarios quedan como *artifacts* de la
ejecución.

## Skins personalizados

Coloca archivos `.json` en el directorio de datos (impreso al iniciar si no
existe):

```json
{
  "name": "mi-skin",
  "background": "#101014",
  "panel": "#1a1a22",
  "accent": "#00ff66",
  "accent_secondary": "#00cc55",
  "text": "#e8e8e8",
  "text_dim": "#8a8a92",
  "warning": "#ff5566",
  "selection": "#00ff6633",
  "corner_radius": 8.0
}
```

## Arquitectura

| Módulo         | Responsabilidad                                          |
| -------------- | -------------------------------------------------------- |
| `app`          | GUI (egui/eframe); solo pinta y despacha acciones        |
| `audio`        | Motor de reproducción (rodio), reloj de posición y captura de amplitud |
| `decoder`      | Decodificación propia con symphonia 0.6 (corrige el bug `mpa: invalid main_data offset` de symphonia 0.5.5 que usa rodio) |
| `playlist`     | Lógica pura de la lista (shuffle, repeat, navegación)    |
| `library`      | Escaneo de directorios y lectura de metadatos (lofty)    |
| `skin`         | Modelo de skin, validación y gestión de temas            |
| `config`       | Persistencia JSON en el directorio de datos del usuario  |

La lógica de negocio está aislada de la GUI y del hardware de audio, lo que
permite cubrirla con pruebas unitarias sin dependencias externas.

## Tests

```sh
cargo test          # 62 pruebas unitarias
cargo clippy --all-targets
cargo fmt --check
```

Las pruebas que dependen de un dispositivo de audio real se omiten
automáticamente si el equipo no tiene salida de audio.

## Estructura

```
src/
  lib.rs       errores y re-exports
  main.rs      arranque de eframe
  app.rs       interfaz gráfica
  audio.rs     reproducción y visualizador
  decoder.rs   decodificación symphonia → fuente de rodio
  playlist.rs  modelo de la lista de reproducción
  library.rs   escaneo y metadatos
  skin.rs      skins y paleta
  config.rs    configuración persistente
skins/         temas JSON embebidos
assets/        ícono de la aplicación (PNG, ICO, .desktop y script generador)
build.rs       incrusta el ícono en el .exe de Windows
```