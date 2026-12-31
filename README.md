# YT Escritorio

[English](README.en.md) · [Descargar para PC](https://github.com/njua4551-commits/yt-escritorio/releases/latest) · [Consumo medido](#verificación-y-límites)

Cliente no oficial de YouTube para Linux y Windows. Buscá videos y Shorts, leé comentarios, escuchá solo el audio o guardá contenido para verlo sin conexión. Las vistas se dibujan con Rust, egui y OpenGL; no hay navegador embebido. El historial y las playlists locales funcionan sin cuenta.

## Instalar en PC

Descargá de [Releases](https://github.com/njua4551-commits/yt-escritorio/releases/latest) el **ZIP** para Linux (x86-64 o ARM64) o Windows (x86-64), extraelo completo y abrí YT Escritorio. En Linux necesitás libmpv; las [dependencias por sistema](#compilar-escritorio) figuran más abajo. Si venís de 0.1.5 o anterior, hacé esta instalación una vez para recibir las próximas versiones desde la app.

## Capturas

![Inicio en Linux, con navegación lateral, categorías y miniaturas reales](docs/screenshots/desktop-home.jpg)

## Uso

- **Playlists:** «Continuar» retoma el video y el segundo guardados en esta PC para cada lista, incluso en modo aleatorio. «Reproducir» empieza de nuevo. Ver el mismo video fuera de la lista no cambia el marcador. Pausar el historial también pausa el guardado de estos marcadores.

- **Campana:** con una sesión del navegador conectada, la app consulta los avisos de YouTube cada 60 segundos mientras está abierta. Podés filtrar los pendientes y marcarlos como leídos en esta sesión. Los enlaces a comentarios o publicaciones se abren en YouTube.

- **Actualizaciones:** la app descarga directamente la última versión estable para tu arquitectura, aunque te hayas saltado varias versiones. Busca al abrirse y luego una vez al día, verifica el SHA-256 del ZIP y abre la nueva versión al reiniciar la app. En **Ajustes → Actualizaciones** podés desactivar la descarga automática o buscar en el momento. Esta opción es independiente de las actualizaciones de `yt-dlp`.
- **Inicio:** elegí una miniatura o pegá un enlace de YouTube en el buscador. Cuando YouTube indica que un video es exclusivo, su miniatura muestra **Solo para miembros**. Si tenés una membresía activa en ese canal, podés reproducirlo con tu sesión de navegador. Si YouTube no entrega recomendaciones, Inicio identifica la selección de búsqueda que muestra en su lugar.
- **Acciones del video:** debajo del reproductor, abrí **…** para guardar o descargar el video. En colaboraciones, tocá los nombres o **Suscribirse** para elegir el canal.
- **Controles del sistema:** mientras reproducís un video o música, seleccioná **YT Escritorio** en el panel multimedia de Linux (MPRIS) o Windows. Podés pausar, reanudar y usar las teclas multimedia. El avance y los cambios de pista dependen del contenido y de los controles que ofrezca tu sistema.
- **Música:** elegí **… → Modo música** debajo del reproductor o activá **Ajustes → Reproducción → Modo música**. Conserva la posición y se puede seguir navegando con el minirreproductor. Prefiere una pista exclusivamente de audio; cuando el directo solo ofrece audio y video juntos, desactiva la decodificación de video. Desactivá la opción para recuperar la imagen.
- **Calidad de video:** en el engranaje → **Calidad**, **Automática** muestra la resolución en uso. Baja si falta video en el búfer y vuelve a subir cuando la conexión se mantiene estable. Si elegís una resolución a mano, la app la mantiene para ese video.
- **Miniaturas:** vistas y fecha debajo del canal, con una línea roja que indica cuánto viste. Al abrir un video en línea se consulta su ID en Return YouTube Dislike sin enviar tu sesión. Pasá el mouse sobre el pulgar hacia abajo para ver la fuente de la estimación. Podés desactivar la consulta en Ajustes.
- **En vivo:** pulsá **EN VIVO** para volver al punto actual. Ante un error de reproducción la app intenta reconectar una vez.
- **Porcentaje de descarga:** suma las pistas de audio y video. El 99 % puede mantenerse durante la conversión; el 100 % indica que el archivo está listo.
- **Doblaje:** el reproductor usa español cuando YouTube ofrece esa pista; si no, reproduce el audio original. En el engranaje del reproductor → **Pista de audio**, elegí otro idioma o **Audio original**. Tu elección queda guardada para los próximos videos, incluso al cerrar la app. También podés cambiarla en **Ajustes → Reproducción → Idioma de audio preferido**.
- **Descargas:** elegí calidad o solo audio. La barra inferior muestra el avance y abre la cola. Podés pausar, reanudar o reintentar desde **Descargas** y abrir los archivos terminados sin conexión.
- **Fragmentos:** marcá **Descargar solo un fragmento** e indicá inicio y fin en segundos, `m:ss` o `h:mm:ss`. Se comprueban las pistas y la duración. Si falla el corte directo, se descarga temporalmente el original para recortarlo en el equipo. Esto puede consumir más datos y espacio. Al reanudar un fragmento se reinicia el corte.
- **Cuenta:** elegí **Iniciar sesión** y el navegador donde ya usás YouTube. Al volver a abrir la app, recupera esa sesión antes de cargar tu Inicio. Si el llavero o la red no están listos, reintenta automáticamente. **Cerrar sesión** olvida el navegador. También podés usar **Conectar con Google OAuth** si tenés un cliente de escritorio propio. El enlace **Comentar en YouTube ↗** abre el video fuera de la app. Podés mirar videos, seguir canales y crear playlists locales sin cuenta.
- **Me gusta:** el botón reacciona al instante. Si aparece un arco alrededor del pulgar, la app está esperando la confirmación de YouTube. La lista local se actualiza al recibirla. Si no llega, el botón vuelve a su estado anterior y aparece un aviso. En **Playlists → Me gusta → Ver en la cuenta** podés consultar los videos que marcaste en YouTube.
- **Historial:** con tu navegador conectado, YouTube guarda el punto de reproducción mientras mirás y al pausar o salir del video. Si lo dejás a la mitad, podés retomarlo ahí en YouTube sin terminarlo primero. **Historial → Cuenta de YouTube** muestra el progreso que devuelve YouTube; si no se puede confirmar, la app te avisa y el punto sigue guardado en esta PC. Precargar, descargar o abrir una miniatura sin reproducir no escribe en tu cuenta. Podés desactivarlo en **Ajustes → Cuenta y privacidad → Sincronizar el progreso con YouTube**.
- **Biblioteca:** en Ajustes se importan suscripciones desde FreeTube, NewPipe y Takeout; la exportación SQLite conserva la biblioteca y las posiciones. Los videos descargados son archivos externos a esa copia. El respaldo no contiene cookies ni tokens OAuth.
- **Vista previa:** pasá el cursor por la barra de tiempo o arrastrá para ver el minuto y, si YouTube las ofrece, las miniaturas. Soltá para saltar al punto elegido. En pantalla completa el cursor se oculta junto con los controles.
- **Canales:** abrí un canal desde su foto o nombre en la búsqueda, los comentarios y las respuestas cuando YouTube incluya el enlace.
- **Shorts:** en Inicio y Suscripciones aparecen en una fila de miniaturas verticales. Usá las flechas para ver más o elegí uno para abrir el reproductor de Shorts.
- **Teclado:** `K` o espacio reproduce/pausa, `M` silencia o recupera el volumen anterior, `↑`/`↓` ajustan el volumen de 5 en 5, `F` cambia pantalla completa y `Alt`+`←` vuelve. En Shorts las flechas verticales cambian de video.
- **Siguiente:** pulsá el botón junto a pausa o `Mayús + N` para pasar al siguiente tema o video de la playlist. Fuera de una lista abre el próximo video recomendado, aunque hayas desactivado la reproducción automática.
- **Navegación:** `J`/`L` retroceden o avanzan 10 segundos, `←`/`→` saltan 5 segundos y `0`–`9` van al 0–90 % del video. Usá `Ctrl`+`←`/`→` para cambiar de capítulo o pasá el puntero por la barra para ver su título.

- **Reproducción precisa:** en pausa, `,` retrocede un fotograma y `.` avanza uno. En videos grabados, `<` y `>` cambian la velocidad en pasos de 0,25×. Con espacio suficiente, la barra muestra el porcentaje de volumen y permite elegir la velocidad directamente.

## Compilar escritorio

Necesitás **Rust estable**, Git, **Python 3.12+**, CMake, un compilador C/C++, Node.js con npm, FFmpeg y libmpv. Los recursos se preparan para la arquitectura en la que se ejecuta el script; no copies una carpeta `resources/bin` ya compilada entre sistemas. La primera compilación requiere Internet.

```sh
python3 scripts/build.py                   # compila y empaqueta en dist/
python3 scripts/build.py --install         # Linux: también registra «YT Escritorio» en el menú
```

| Sistema | Requisitos y salida |
| --- | --- |
| Linux | libmpv con cabeceras, `pkg-config`, OpenGL/EGL, Wayland o X11 y Xext, un portal de escritorio para el selector de archivos. El proveedor de integridad usa Node y canvas (puede requerir Cairo y Pango para compilar). La salida es `dist/yt-escritorio/yt-escritorio`. El lanzador instalado apunta a esa carpeta. |
| macOS (solo desde el código fuente) | Xcode Command Line Tools; instalá `mpv`, `ffmpeg`, `cmake` y `node` con Homebrew. Salida: `dist/YT Escritorio.app`, con firma ad hoc para uso local. libmpv y sus dependencias de Homebrew deben estar instaladas en el equipo de destino. |
| Windows | Rust MSVC, Visual Studio Build Tools con C++, CMake, FFmpeg y Node en `PATH`. Ejecutá `py -3 scripts/build.py`; el script descarga libmpv, comprueba su SHA-256 y genera `mpv.lib` para MSVC. El ejecutable y las DLL quedan en `dist/yt-escritorio/`. Para usar otra copia de libmpv, indicá su biblioteca de importación en `LIB` y sus DLL en `MPV_DLL_DIR`. |

El ejecutable acepta una búsqueda, una URL o un archivo local:

```sh
./dist/yt-escritorio/yt-escritorio 'https://www.youtube.com/watch?v=jNQXAC9IVRw'
./dist/yt-escritorio/yt-escritorio '/ruta/a/video.mp4'
```

El sidecar `yt-dlp` y sus actualizaciones se verifican con SHA-256. El proveedor `bgutil` empaquetado se ejecuta bajo demanda, sin mantener un servidor Node abierto. El dictado usa Whisper local; el modelo se descarga en el primer uso.

[Compilaciones nativas](https://github.com/njua4551-commits/yt-escritorio/actions/workflows/desktop.yml) muestra el resultado de compilar el ejecutable y correr las pruebas locales en Linux y Windows.

Para mantenedores: [el workflow de publicación](.github/workflows/desktop-release.yml) publica los tres ZIP y `SHA256SUMS.txt` cuando se sube un tag `vX.Y.Z` que coincide con `Cargo.toml`. `python3 scripts/build.py --archive` genera el ZIP de la plataforma local.

## Estructura

```text
src/main.rs          Entrada de escritorio y apertura de enlaces/archivos.
src/app/             Navegación, tareas, reproducción y estados de biblioteca/cuenta.
src/ui/              Componentes egui y vistas adaptables al tamaño de la ventana.
src/api/             Feeds, búsqueda, continuaciones, comentarios y acciones de cuenta.
src/account.rs       Sesiones de navegador y OAuth con PKCE.
src/extract.rs       Resolución, formatos, audio, capítulos, subtítulos y SponsorBlock.
src/player/          Reproducción libmpv, superficie nativa y render OpenGL.
src/downloads.rs     Cola persistente, procesos de descarga y control de archivos.
src/images.rs        Miniaturas en disco y caché limitada de texturas.
src/data.rs, db.rs   Modelos, SQLite, migraciones, importación y respaldo.
migrations/          Esquema versionado. El avance está asociado a video_id.
resources/           Marca, iconos y sidecars por plataforma.
scripts/             Preparación de recursos, empaquetado e instalación.
src/verification.rs   Pruebas de biblioteca y de integración con datos públicos.
```

El esquema inicial está en [`migrations/001_library.sql`](migrations/001_library.sql): `videos`, `channels`, `subscriptions`, `history`, `playlists`, `playlist_items`, `downloads`, `comments_cache`, `searches` y `settings`. En Linux la biblioteca normalmente está en `~/.local/share/ytescritorio/biblioteca.sqlite3`.

## Verificación y límites

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo test --release -- --include-ignored --nocapture  # requiere conexión, yt-dlp y FFmpeg
```

En la PC de desarrollo (i5‑7300HQ, Intel HD 630, Wayland, 1280×800) se midió el **proceso de la app** con perfiles nuevos. El archivo usado para comparar Música y Video tenía una pista H.264 de 1920×1080 y una AAC. La salida de audio se dirigió a un dispositivo nulo.

| Estado | Memoria residente (RSS) | CPU, % de un núcleo |
|---|---:|---:|
| Inicio, después de cargar | 130 MiB | 0 % |
| Mismo archivo, modo música | 146 MiB | 1 % |
| Mismo archivo, video 1080p | 214 MiB | 36,5 % |

La primera ventana de Inicio se presentó en 0,44 s; no se vació la caché del sistema. En X11 virtual con renderizado por software, Inicio subió a 185 MiB y 1,55 s. Estas muestras no incluyen los picos de `yt-dlp` o FFmpeg al resolver o descargar.

Se probaron con datos públicos la búsqueda y su segunda página, comentarios, Shorts, resolución de formatos, video, música y decodificación offline. Se comprobó que el progreso sobrevive al cierre y que la grilla no salta al hacer scroll. La interfaz se probó en Linux. En Windows y macOS pasaron la compilación nativa y las pruebas automáticas sin red. No se hicieron pruebas interactivas en esos dos sistemas ni de escritura con una cuenta personal.

- El crate histórico `mpv` llama a funciones eliminadas de libmpv: se usa `libmpv2` con el nombre `mpv`. X11 y Windows incrustan una ventana hija con `wid`; Wayland nativo y macOS dibujan los fotogramas mediante la API OpenGL de libmpv.
- YouTube determina qué formatos, subtítulos, imágenes de previsualización, contadores, capítulos y continuaciones existen. No publica el total de «No me gusta». Un video privado, protegido o restringido puede no ser reproducible con la sesión disponible. El cliente no inventa datos ausentes.
- Los endpoints internos cambian sin aviso. Las pruebas públicas no escriben comentarios ni modifican cuentas personales. OAuth no expone todas las operaciones de InnerTube; para esas operaciones se requiere la sesión de YouTube.
- El idioma principal de la interfaz es español. La opción de inglés cambia el idioma solicitado a YouTube y los textos principales; parte de los controles sigue en español.
- Las miniaturas se cargan con concurrencia limitada y las texturas sin uso se liberan. El controlador gráfico, el códec, la resolución y los procesos temporales de extracción influyen en el consumo; no hay un límite universal de RAM garantizado.
