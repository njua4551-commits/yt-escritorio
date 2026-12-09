# YT Escritorio

[English](README.en.md) · [Descargar APK](https://github.com/njua4551-commits/yt-escritorio/releases/latest) · [Consumo medido](#verificación-y-límites)

Cliente no oficial de YouTube para escritorio y Android. Buscá videos y Shorts, leé comentarios, escuchá solo el audio o guardá contenido para verlo sin conexión. Las vistas se dibujan con Rust, egui y OpenGL; no hay navegador embebido. El historial y las playlists locales funcionan sin cuenta.

## Instalar en Android

1. Descargá el [APK para la mayoría de los celulares (ARM64)](https://github.com/njua4551-commits/yt-escritorio/releases/latest/download/YT-Escritorio-arm64-v8a.apk). Para un teléfono con Android **de 32 bits**, elegí [ARMv7](https://github.com/njua4551-commits/yt-escritorio/releases/latest/download/YT-Escritorio-armeabi-v7a.apk). [x86_64](https://github.com/njua4551-commits/yt-escritorio/releases/latest/download/YT-Escritorio-x86_64.apk) es para emuladores o equipos Intel.
2. Abrí el `.apk` desde Descargas. Si Android lo pide, permití **Instalar apps desconocidas** para la aplicación con la que lo abriste. Requiere Android 8 o posterior.
3. Si tenés **0.1.5 o anterior**, instalá el APK nuevo encima del anterior una vez. Tu biblioteca se conserva. A partir de **0.1.6**, la app descarga las actualizaciones: tocá **Instalar actualización** y confirmá en Android. La primera vez puede pedirte que permitas instalar apps desde YT Escritorio.

## Instalar en PC

Descargá de [Releases](https://github.com/njua4551-commits/yt-escritorio/releases/latest) el **ZIP** de tu sistema y arquitectura, extraelo completo y abrí YT Escritorio. En Linux y macOS necesitás libmpv; las [dependencias por sistema](#compilar-escritorio) figuran más abajo. Si venís de 0.1.5 o anterior, hacé esta instalación una vez para recibir las próximas versiones desde la app.

## Capturas

![Inicio en Linux, con navegación lateral, categorías y miniaturas reales](docs/screenshots/desktop-home.jpg)

| Video en Android | Imagen en imagen sobre el inicio del teléfono |
|:--|:--|
| <img src="docs/screenshots/android-video.png" width="260" alt="Video de YouTube, controles de música y comentarios en Android"> | <img src="docs/screenshots/android-pip.png" width="260" alt="El mismo video en la ventana flotante de Android"> |

## Uso

- **Actualizaciones:** en PC y Android, la app busca una versión estable al abrirse y luego una vez al día mientras sigue abierta. Descarga el paquete de tu arquitectura y comprueba su SHA-256. En PC la versión nueva se abre desde el mismo lanzador la próxima vez; no corta la reproducción. En Android podés elegir **Más tarde** y volver a **Ajustes → Actualizaciones** para instalar. Ahí también podés desactivar la descarga automática o buscar en el momento. Esta opción es independiente de las actualizaciones de `yt-dlp`.
- **Inicio:** elegí una miniatura o escribí un título, un enlace de YouTube o un enlace corto en el buscador. Si YouTube no entrega recomendaciones, Inicio identifica la selección de búsqueda que muestra en su lugar.
- **Música:** tocá **Música** debajo del reproductor o activá **Ajustes → Reproducción → Modo música**. Conserva la posición y se puede seguir navegando con el minirreproductor. Prefiere una pista exclusivamente de audio; cuando el directo solo ofrece audio y video juntos, desactiva la decodificación de video. Volvé a tocar el botón para recuperar la imagen.
- **Descargas:** elegí calidad o solo audio, y opcionalmente un tramo. Las descargas terminadas se abren desde **Descargas** sin volver a resolver una URL. **Abrir archivo** reproduce audio o video del equipo; en Android se usa el selector del sistema sin duplicar el archivo. Podés pausar una descarga y recuperar su archivo parcial tras cerrar y volver a abrir la aplicación.
- **Android:** en modo video, el botón Inicio del teléfono pasa a imagen en imagen si el sistema lo permite. En modo música, la notificación y la pantalla de bloqueo permiten pausar o reanudar. La reproducción usa un servicio multimedia; no hace falta mantener encendida la pantalla. Cerrar el reproductor desde su notificación detiene el servicio.
- **Tu cuenta en Android:** en **Menú → [Cuenta de YouTube](docs/screenshots/android-sign-in.png)**, tocá **Mis suscripciones** o **Mis playlists**. Se abre esa sección de YouTube con la sesión de tu navegador predeterminado. Si ya iniciaste sesión ahí, no tenés que volver a hacerlo. Con **Atrás** volvés a YT Escritorio. Es una pestaña del navegador: tus listas locales siguen separadas. En la app podés leer comentarios públicos; para publicar necesitás una cuenta conectada dentro de la app.
- **Conectar dentro de YT Escritorio (Android):** con una sesión interna activa podés ver tus suscripciones y abrir tus playlists desde la app. En ese apartado también sigue la importación de un archivo de sesión. Para usar el selector de Google, aún falta que el distribuidor registre el APK; elegir una cuenta por sí solo no completa el acceso. Esto no afecta los dos botones del navegador.
- **Cuenta en PC:** elegí **Iniciar sesión** y el navegador donde ya usás YouTube, o **Conectar con Google OAuth** si tenés un cliente de escritorio propio. El enlace **Comentar en YouTube ↗** debajo de un video abre ese video fuera de la app. En ambos sistemas podés mirar videos, seguir canales y crear playlists locales sin cuenta.
- **Biblioteca:** en Ajustes se importan suscripciones desde FreeTube, NewPipe y Takeout; la exportación SQLite conserva la biblioteca y las posiciones. Los videos descargados son archivos externos a esa copia. El respaldo no contiene cookies ni tokens OAuth.
- **Teclado:** `K` o espacio reproduce/pausa, `M` silencia, `F` cambia pantalla completa y `Alt`+`←` vuelve. En Shorts usá la rueda, las flechas o un gesto vertical.

## Compilar escritorio

Necesitás **Rust estable**, Git, **Python 3.12+**, CMake, un compilador C/C++, Node.js con npm, FFmpeg y libmpv. Los recursos se preparan para la arquitectura en la que se ejecuta el script; no copies una carpeta `resources/bin` ya compilada entre sistemas. La primera compilación requiere Internet.

```sh
python3 scripts/build.py                   # compila y empaqueta en dist/
python3 scripts/build.py --install         # Linux: también registra «YT Escritorio» en el menú
```

| Sistema | Requisitos y salida |
| --- | --- |
| Linux | libmpv con cabeceras, `pkg-config`, OpenGL/EGL, Wayland o X11 y Xext, un portal de escritorio para el selector de archivos. El proveedor de integridad usa Node y canvas (puede requerir Cairo y Pango para compilar). La salida es `dist/yt-escritorio/yt-escritorio`. El lanzador instalado apunta a esa carpeta. |
| macOS | Xcode Command Line Tools; instalá `mpv`, `ffmpeg`, `cmake` y `node` con Homebrew. Salida: `dist/YT Escritorio.app`, con firma ad hoc para uso local. libmpv y sus dependencias de Homebrew deben estar instaladas en el equipo de destino. |
| Windows | Rust MSVC, Visual Studio Build Tools con C++, CMake, FFmpeg y Node en `PATH`. Ejecutá `py -3 scripts/build.py`; el script descarga libmpv, comprueba su SHA-256 y genera `mpv.lib` para MSVC. El ejecutable y las DLL quedan en `dist/yt-escritorio/`. Para usar otra copia de libmpv, indicá su biblioteca de importación en `LIB` y sus DLL en `MPV_DLL_DIR`. |

El ejecutable acepta una búsqueda, una URL o un archivo local:

```sh
./dist/yt-escritorio/yt-escritorio 'https://www.youtube.com/watch?v=jNQXAC9IVRw'
./dist/yt-escritorio/yt-escritorio '/ruta/a/video.mp4'
```

El sidecar `yt-dlp` y sus actualizaciones se verifican con SHA-256. El proveedor `bgutil` empaquetado se ejecuta bajo demanda, sin mantener un servidor Node abierto. El dictado de escritorio usa Whisper local; el modelo se descarga en el primer uso. Android usa el reconocedor de voz que tenga instalado el sistema.

[Compilaciones nativas](https://github.com/njua4551-commits/yt-escritorio/actions/workflows/desktop.yml) muestra el resultado de compilar el ejecutable y correr las pruebas locales en Windows y macOS.

## Compilar el APK

Se necesita JDK 17 o 21, Android SDK Platform 35, Build Tools 35, NDK **28.2.13676358** y Rust estable con rustup. `ANDROID_HOME` apunta al SDK; `ANDROID_NDK_HOME` permite elegir otra ubicación del NDK. El script descarga Gradle verificando su hash y agrega los targets Rust necesarios.

```sh
python3 scripts/android.py                        # ARM de 64 y 32 bits
python3 scripts/android.py --abi arm64-v8a        # teléfonos ARM64
python3 scripts/android.py --abi x86_64           # emulador x86-64
adb install -r dist/android/YT-Escritorio-arm64-v8a.apk
```

Hay un APK por arquitectura para no duplicar Python, FFmpeg ni la biblioteca Rust. El código Rust se optimiza en `release`. El comando local por defecto usa tu clave de desarrollo. Las versiones de **Releases** usan una **clave de distribución estable**. Una instalación de desarrollo no se puede actualizar con un APK firmado por otra clave.

**Inicio con Google (configuración del distribuidor):** habilitá **YouTube Data API v3** en Google Cloud y registrá un [cliente OAuth de Android](https://developer.android.com/identity/authorization) para `org.escritorio.yt`. La huella SHA‑1 pública del APK de Releases es `6B:F4:FF:91:76:DF:BF:7B:4E:11:56:0A:7C:CE:22:4D:1C:90:1E:7D`. En Google Auth Platform configurá el consentimiento para `https://www.googleapis.com/auth/youtube.force-ssl` (comentarios, valoraciones y listas) y los usuarios de prueba o la verificación que Google requiera. Revisá las [condiciones de YouTube](https://developers.google.com/youtube/terms/developer-policies), en particular las de descargas, audio separado y reproducción en segundo plano, antes de habilitar acceso público. El APK no necesita un secreto de cliente; el usuario no configura el proyecto.

Para mantenedores: [el workflow de publicación](.github/workflows/android-release.yml) verifica la firma de los tres APK y los publica junto con [los ZIP de escritorio](.github/workflows/desktop-release.yml) y `SHA256SUMS.txt`. Hay paquetes para Linux y macOS (x86-64 y ARM64), y Windows x86-64. `python3 scripts/build.py --archive` genera el ZIP de la plataforma local. El tag `vX.Y.Z` debe coincidir con `Cargo.toml`. El repositorio necesita los secretos `ANDROID_KEYSTORE_BASE64` (PKCS12 con alias `yt-escritorio`) y `ANDROID_KEY_PASSWORD`. Para reproducir la firma localmente, apuntá `YT_KEYSTORE` a ese archivo, pasá `YT_KEY_PASSWORD` por el entorno y ejecutá `python3 scripts/android.py --release`. Las claves no van en Git.

## Estructura

```text
src/main.rs          Entrada de escritorio y apertura de enlaces/archivos.
src/mobile.rs        Entrada Android; comparte la aplicación, el modelo y las vistas.
src/app/             Navegación, tareas, reproducción y estados de biblioteca/cuenta.
src/ui/              Componentes egui y vistas adaptables de escritorio y teléfono.
src/api/             Feeds, búsqueda, continuaciones, comentarios y acciones de cuenta.
src/account.rs       Sesiones de navegador y OAuth con PKCE.
src/extract.rs       Resolución, formatos, audio, capítulos, subtítulos y SponsorBlock.
src/player/          Reproducción libmpv, superficie nativa y render OpenGL.
src/android/         Puente JNI, extractor móvil y controles de reproducción.
src/downloads.rs     Cola persistente, procesos de descarga y control de archivos.
src/images.rs        Miniaturas en disco y caché limitada de texturas.
src/data.rs, db.rs   Modelos, SQLite, migraciones, importación y respaldo.
migrations/          Esquema versionado. El avance está asociado a video_id.
android/app/         NativeActivity, servicio Media3, controles de bloqueo y PiP.
resources/           Marca, iconos y sidecars por plataforma.
scripts/             Preparación de recursos, empaquetado e instalación.
src/verification.rs   Pruebas de biblioteca y de integración con datos públicos.
```

El esquema inicial está en [`migrations/001_library.sql`](migrations/001_library.sql): `videos`, `channels`, `subscriptions`, `history`, `playlists`, `playlist_items`, `downloads`, `comments_cache`, `searches` y `settings`. En Linux la biblioteca normalmente está en `~/.local/share/ytescritorio/biblioteca.sqlite3`; en Android, en el espacio privado de la aplicación.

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

La primera ventana de Inicio se presentó en 0,44 s; no se vació la caché del sistema. En X11 virtual con renderizado por software, Inicio subió a 185 MiB y 1,55 s. Estas muestras no incluyen los picos de `yt-dlp` o FFmpeg al resolver o descargar. En un emulador Android 11, la música siguió avanzando con la pantalla bloqueada: 70 MiB de PSS y 176 MiB de RSS. PSS distribuye las páginas compartidas entre procesos; no es equivalente a RSS.

Se probaron con datos públicos la búsqueda y su segunda página, comentarios, Shorts, resolución de formatos, video, música y decodificación offline. Se comprobó que el progreso sobrevive al cierre, que la grilla no salta al hacer scroll y que Android reproduce un video remoto y mantiene la imagen en imagen al ir a Inicio. La interfaz se probó en Linux y en un emulador Android x86_64; las variantes ARM se compilan por separado. En Windows y macOS pasaron la compilación nativa y las pruebas automáticas sin red. No se hicieron pruebas interactivas en esos dos sistemas, en teléfonos físicos ni de escritura con una cuenta personal.

- El crate histórico `mpv` llama a funciones eliminadas de libmpv: se usa `libmpv2` con el nombre `mpv`. X11 y Windows incrustan una ventana hija con `wid`; Wayland nativo y macOS dibujan los fotogramas mediante la API OpenGL de libmpv. Android usa Media3 para integrarse con los decodificadores y el ciclo de vida del sistema.
- YouTube determina qué formatos, subtítulos, imágenes de previsualización, contadores, capítulos y continuaciones existen. No publica el total de «No me gusta». Un video privado, protegido o restringido puede no ser reproducible con la sesión disponible. El cliente no inventa datos ausentes.
- Los endpoints internos cambian sin aviso. Las pruebas públicas no escriben comentarios ni modifican cuentas personales. OAuth no expone todas las operaciones de InnerTube; para esas operaciones se requiere la sesión de YouTube.
- El idioma principal de la interfaz es español. La opción de inglés cambia el idioma solicitado a YouTube y los textos principales; parte de los controles sigue en español.
- Las miniaturas se cargan con concurrencia limitada y las texturas sin uso se liberan. En el teléfono, el valor inicial es 480p y una descarga simultánea. El controlador gráfico, el códec, la resolución y los procesos temporales de extracción influyen en el consumo; no hay un límite universal de RAM garantizado.
