# YT Escritorio

[Español](README.md) · [Download an APK](https://github.com/njua4551-commits/yt-escritorio/releases/latest) · [Measured performance](#measured-performance)

An unofficial native YouTube client for desktop and Android. Search for videos or Shorts, read comments, listen without decoding video, and download content for offline playback. The interface is drawn in Rust with egui and OpenGL. It does not embed a browser. Local history, subscriptions and playlists work without a Google account.

## Install on Android

1. Download the [ARM64 APK for most phones](https://github.com/njua4551-commits/yt-escritorio/releases/latest/download/YT-Escritorio-arm64-v8a.apk). For a **32-bit Android system**, choose [ARMv7](https://github.com/njua4551-commits/yt-escritorio/releases/latest/download/YT-Escritorio-armeabi-v7a.apk). The [x86_64 APK](https://github.com/njua4551-commits/yt-escritorio/releases/latest/download/YT-Escritorio-x86_64.apk) is for Intel devices and emulators.
2. Open the `.apk` in Downloads. If Android asks, allow **Install unknown apps** for the app you opened it from. Android 8.0 (API 26) or later is required.
3. If you have **0.1.5 or earlier**, install the new APK over the old one once. Your library stays on the device. From **0.1.6**, updates download automatically: tap **Install update** and confirm in Android. The first time, Android may ask you to allow installs from YT Escritorio.

## Install on desktop

Download the **ZIP** for your OS and architecture from [Releases](https://github.com/njua4551-commits/yt-escritorio/releases/latest), extract the whole package and open YT Escritorio. Linux and macOS require libmpv; see [system dependencies](#build-from-source). Install once if you are on 0.1.5 or earlier to receive future updates in the app.

## Screenshots

![Linux home feed with categories, sidebar and real thumbnails](docs/screenshots/desktop-home.jpg)

| Watching on Android | Picture-in-picture over the Android home screen |
|:--|:--|
| <img src="docs/screenshots/android-video.png" width="260" alt="A YouTube video playing with the Music button and comments below"> | <img src="docs/screenshots/android-pip.png" width="260" alt="A complete video frame in Android's floating window"> |

## Using the app

- **Find and watch:** type a title or paste a YouTube link. If YouTube offers no recommendations, Home labels the public search selection it uses instead. Continue Watching and your position are stored locally.
- **Music:** tap **Música** below the player to keep the same position and switch to audio only. When the source offers separate tracks, only audio is fetched. For a combined track, the video decoder stays off. On Android the media notification and lock screen provide playback controls. In video mode, going Home switches to picture-in-picture on supported devices.
- **Downloads:** choose a resolution, audio format or time range. Pause, resume or retry from the queue. Completed downloads and local files play without resolving a YouTube URL. Android opens existing files through its system picker.
- **Your account on Android:** open **Menu → [Cuenta de YouTube](docs/screenshots/android-sign-in.png)** and tap **Mis suscripciones** (my subscriptions) or **Mis playlists** (my playlists). This opens that section of YouTube using your default browser's session. If you already signed in there, you don't need to sign in again. Press **Back** to return to YT Escritorio. Your local lists stay separate. You can read public comments in the app; posting requires an in-app account.
- **Connecting inside YT Escritorio (Android):** with an active in-app session, you can view subscriptions and open your playlists directly in the app. **Conectar dentro de YT Escritorio** also offers session file import. The Google account chooser still requires the publisher to register the signed APK before it can authorize access. The two browser buttons work independently.
- **Desktop account:** choose **Sign in** and the browser where you already use YouTube, or **Conectar con Google OAuth** with your own desktop client. **Comentar en YouTube ↗** beneath a video opens that video outside the app. On either platform you can watch, follow channels locally and create local playlists without signing in.
- **App updates:** desktop and Android check for stable releases when open, at most once a day. The app downloads the package for your architecture and verifies its SHA-256. On desktop the same launcher opens the new version next time, without interrupting playback. On Android, choose **Later** to postpone installation. **Settings → App updates** lets you install a pending update, check now, or disable automatic downloads independently of `yt-dlp` updates.
- **Library:** import subscriptions from FreeTube, NewPipe or Google Takeout. SQLite export includes local playlists, history and positions, not media files, cookies or OAuth tokens.
- **Keyboard:** `K` or Space plays/pauses, `M` mutes, `F` toggles fullscreen and `Alt`+Left goes back. Navigate Shorts with the wheel, arrows or a vertical swipe.

## Measured performance

Measured the **app process** on an i5-7300HQ with Intel HD 630 graphics, a 1280×800 Wayland output and fresh application profiles. Music and video used the same H.264 1920×1080 / AAC file. Audio was routed to a null output. CPU percentages are relative to **one core**.

| State | Resident memory (RSS) | CPU |
|---|---:|---:|
| Home after loading | 130 MiB | 0% |
| Music mode | 146 MiB | 1% |
| 1080p video | 214 MiB | 36.5% |

The first Home frame was presented in 0.44 s with the OS file cache intact. With X11 software rendering, Home measured 185 MiB and 1.55 s. On an Android 11 emulator, music continued with the screen asleep (70 MiB PSS, 176 MiB RSS). PSS divides shared pages between processes; RSS does not. These samples exclude transient `yt-dlp` and FFmpeg work and are not RAM limits for every device or stream.

## Build from source

**Desktop:** stable Rust, Python 3.12+, Git, CMake, a C/C++ toolchain, Node.js/npm, FFmpeg and libmpv. Run `python3 scripts/build.py` on the target OS. The first build downloads and verifies the external tools.

| System | Dependencies and output |
|---|---|
| Linux | Install libmpv development files, `pkg-config`, OpenGL/EGL, X11/Xext or Wayland and a desktop portal. Building the token provider may require Cairo and Pango. `python3 scripts/build.py --install` creates **YT Escritorio** in the app menu; keep `dist/yt-escritorio/` in place. |
| macOS | Xcode command-line tools and Homebrew `mpv ffmpeg cmake node`. Output: `dist/YT Escritorio.app` (ad-hoc signed). The target Mac needs Homebrew libmpv and its dependencies. |
| Windows | Rust MSVC, Visual Studio Build Tools with C++, CMake, FFmpeg and Node on `PATH`. Run `py -3 scripts/build.py`; the script downloads libmpv, verifies its SHA-256 and builds `mpv.lib` for MSVC. The executable and DLLs are in `dist/yt-escritorio/`. To use a different libmpv, put its import library on `LIB` and set `MPV_DLL_DIR` to its DLL directory. |

[Native desktop builds](https://github.com/njua4551-commits/yt-escritorio/actions/workflows/desktop.yml) shows the results of building the executable and running local tests on Windows and macOS.

The desktop executable accepts search text, a URL or a local file. `yt-dlp` updates are SHA-256 checked. The integrity provider runs on demand. Desktop voice search uses local Whisper (the model is downloaded on first use); Android uses the system recognizer.

**Android:** JDK 17 or 21, SDK Platform 35, Build Tools 35 and NDK `28.2.13676358`. Set `ANDROID_HOME`. `python3 scripts/android.py` builds both ARM variants; use `--abi x86_64` for an emulator. Locally built test APKs use your development key and cannot update a build signed by someone else.

**Google sign-in (publisher setup):** enable **YouTube Data API v3** in Google Cloud and register an [Android OAuth client](https://developer.android.com/identity/authorization) for `org.escritorio.yt`. The public SHA‑1 fingerprint of the release APK is `6B:F4:FF:91:76:DF:BF:7B:4E:11:56:0A:7C:CE:22:4D:1C:90:1E:7D`. Configure consent for `https://www.googleapis.com/auth/youtube.force-ssl` (comments, ratings and playlists) and test users or verification as required by Google. Review the [YouTube developer policies](https://developers.google.com/youtube/terms/developer-policies), especially those on downloading, separate audio and background playback, before enabling public access. The APK needs no client secret; end users do not configure the project.

**Publishing:** [the release workflow](.github/workflows/android-release.yml) builds a `vX.Y.Z` tag matching `Cargo.toml`, verifies signatures and publishes three APKs, [desktop ZIPs](.github/workflows/desktop-release.yml) and `SHA256SUMS.txt`. Desktop targets are Linux and macOS (x86-64 and ARM64) and Windows x86-64. Run `python3 scripts/build.py --archive` to produce the local platform ZIP. APKs use the repository secrets `ANDROID_KEYSTORE_BASE64` (PKCS12 with alias `yt-escritorio`) and `ANDROID_KEY_PASSWORD`. To build the same distribution locally, set `YT_KEYSTORE` and `YT_KEY_PASSWORD` and pass `--release`.

## Verification and limitations

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo test --release -- --include-ignored --nocapture  # public network integration
```

- Tested real search and pagination, comments, Shorts, format resolution, video and audio-only playback, offline decoding, persistent progress and scrolling. Android playback was checked against a public stream, with picture-in-picture and screen-off audio also exercised.
- The interface was exercised on Linux and an Android 11 x86_64 emulator. ARM variants are built separately. Native builds and offline automated tests passed on Windows and macOS; their interfaces, physical phones and authenticated writes have not been tested here.
- YouTube determines available formats, captions, thumbnails, chapters and continuations. It does not publish total dislike counts. Private or restricted videos depend on the account, and internal endpoints can change without notice.
- Spanish is the primary UI language. English changes the requested YouTube language and main navigation; some controls remain in Spanish.
- Desktop uses `libmpv2` because the original `mpv` crate expects removed libmpv functions. X11 and Windows use a native child window; Wayland and macOS use the render API. Android uses Media3, native codecs and a media service.

## Source map

`src/app` handles navigation and tasks; `src/ui` draws the views; `src/api` and `src/extract.rs` fetch data and resolve media. `src/player` is the desktop backend and `src/android` connects Rust to `android/app`. `src/downloads.rs` manages the persistent queue. [`migrations/001_library.sql`](migrations/001_library.sql) defines the ten library tables. Packaging and verified resource downloads live in `scripts/`.
