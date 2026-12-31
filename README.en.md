# YT Escritorio

[Español](README.md) · [Download for desktop](https://github.com/njua4551-commits/yt-escritorio/releases/latest) · [Measured performance](#measured-performance)

An unofficial native YouTube client for Linux and Windows. Search for videos or Shorts, read comments, listen without decoding video, and download content for offline playback. The interface is drawn in Rust with egui and OpenGL. It does not embed a browser. Local history, subscriptions and playlists work without a Google account.

## Install on desktop

Download the **ZIP** for Linux (x86-64 or ARM64) or Windows (x86-64) from [Releases](https://github.com/njua4551-commits/yt-escritorio/releases/latest), extract the whole package and open YT Escritorio. Linux requires libmpv; see [system dependencies](#build-from-source). Install once if you are on 0.1.5 or earlier to receive future updates in the app.

## Screenshots

![Linux home feed with categories, sidebar and real thumbnails](docs/screenshots/desktop-home.jpg)

## Using the app

- **Playlists:** “Continuar” resumes each playlist at its own video and time on this computer, including shuffled queues. “Reproducir” starts over. Watching the same video elsewhere leaves the bookmark intact. Pausing watch history also pauses bookmark updates.

- **Notifications:** with a connected browser session, the app checks YouTube every 60 seconds while open. Filter unread items or mark them as read for this session. Comment and post links open on YouTube.

- **Find and watch:** type a title or paste a YouTube link. A **Members only** label on the thumbnail identifies restricted videos when YouTube supplies that information. You can still play them with a connected browser account that has the required membership. If YouTube offers no recommendations, Home labels the public search selection it uses instead.
- **Video actions:** open **…** below the player to save or download the video. For collaborations, select the names or **Suscribirse** to choose a channel.
- **System controls:** while playing video or music, select **YT Escritorio** in the Linux (MPRIS) or Windows media panel. You can pause, resume and use media keys. Seeking and track navigation depend on the content and the controls your system offers.
- **Music:** select **… → Modo música** below the player to keep the same position and switch to audio only. When the source offers separate tracks, only audio is fetched. For a combined track, the video decoder stays off.
- **Video quality:** in the player gear → **Quality**, **Auto** shows the current resolution. It switches down when the buffer runs low and back up after the connection stabilizes. Choosing a resolution manually keeps it fixed for that video.
- **Thumbnails:** views and date below the channel, with a red line for watch progress. Opening an online video sends its ID to Return YouTube Dislike without your session. Hover over the thumbs-down button for the source of the estimate. You can disable this lookup in Settings.
- **Live streams:** click **EN VIVO** to return to the live edge. Playback errors trigger one automatic reconnection attempt.
- **Download progress:** audio and video tracks count together. Conversion can stay at 99%; 100% means the file is ready.
- **Dubbing:** Spanish plays when YouTube offers that audio track; otherwise the original plays. Use the player gear → **Audio track** to choose another language or **Original audio**. Your choice is remembered for future videos and after restarting. You can also change it in **Settings → Playback → Preferred audio language**.
- **Downloads:** choose a resolution or audio format. The progress bar at the bottom opens the queue, where you can pause, resume, retry or open completed files offline.
- **Clips:** enter start and end times in seconds, `m:ss` or `h:mm:ss`. The app checks the tracks and duration. If direct clipping fails, it temporarily downloads the original to trim it locally. This may use extra data and disk space. Resuming a clip restarts the cut.
- **Account:** choose **Sign in** and the browser where you already use YouTube. The next time you open the app, it restores that session before loading your Home feed. If the keyring or network isn't ready, it retries automatically. Signing out forgets the browser. You can also use **Conectar con Google OAuth** with your own desktop client. **Comentar en YouTube ↗** opens the video outside the app. You can watch, follow channels locally and create local playlists without signing in.
- **Likes:** the button reacts immediately. An arc around the thumb means the app is waiting for YouTube to confirm your vote. The local list updates on confirmation. If confirmation never arrives, the button returns to its previous state and a message appears. Under **Playlists → Me gusta → Ver en la cuenta** you can see videos you liked on YouTube.
- **Watch history:** with your browser connected, YouTube saves your position as you watch and when you pause or leave a video. Stop halfway and you can resume there on YouTube without finishing the video first. **Watch history → YouTube account** shows the progress YouTube reports. If the point can't be confirmed, the app lets you know; this PC also keeps a local position. Preloading, downloading or opening a thumbnail without playing won't write to your account. Turn sync off under **Settings → Account and privacy → Sync playback progress with YouTube**.
- **App updates:** the app downloads the latest stable version for your architecture directly, even if you skipped several releases. It checks on startup and daily, verifies the ZIP's SHA-256 and opens the new version on the next launch. **Settings → App updates** lets you check now or disable automatic downloads independently of `yt-dlp` updates.
- **Library:** import subscriptions from FreeTube, NewPipe or Google Takeout. SQLite export includes local playlists, history and positions, not media files, cookies or OAuth tokens.
- **Seek preview:** hover over the timeline or drag to see the timestamp and thumbnails when YouTube provides them. Release to jump to that point. In fullscreen, the cursor hides with the controls.
- **Channels:** click a name or avatar in search results, comments or replies to open the channel when YouTube provides a link.
- **Shorts:** Home and Subscriptions show Shorts in a row of vertical thumbnails. Use the arrows to browse more or select one to open the Shorts player.
- **Keyboard:** `K` or Space plays/pauses, `M` mutes or restores the previous volume, `↑`/`↓` adjust volume in steps of 5, `F` toggles fullscreen and `Alt`+Left goes back. In Shorts the vertical arrows change videos.
- **Next:** click the button beside pause or press `Shift + N` to play the next song or video in the playlist. Outside a playlist, this opens the next recommended video even when autoplay is off.
- **Navigation:** `J`/`L` skip back or forward 10 seconds, `←`/`→` skip 5 seconds and `0`–`9` jump to 0–90% of the video. Use `Ctrl`+`←`/`→` to change chapters or hover over the timeline to see the chapter title.

- **Precise playback:** while paused, `,` steps back one frame and `.` advances one frame. For recorded videos, `<` and `>` change speed in 0.25× steps. Wide players show the volume percentage and a speed menu.

## Measured performance

Measured the **app process** on an i5-7300HQ with Intel HD 630 graphics, a 1280×800 Wayland output and fresh application profiles. Music and video used the same H.264 1920×1080 / AAC file. Audio was routed to a null output. CPU percentages are relative to **one core**.

| State | Resident memory (RSS) | CPU |
|---|---:|---:|
| Home after loading | 130 MiB | 0% |
| Music mode | 146 MiB | 1% |
| 1080p video | 214 MiB | 36.5% |

The first Home frame was presented in 0.44 s with the OS file cache intact. With X11 software rendering, Home measured 185 MiB and 1.55 s. These samples exclude transient `yt-dlp` and FFmpeg work and are not RAM limits for every device or stream.

## Build from source

**Desktop:** stable Rust, Python 3.12+, Git, CMake, a C/C++ toolchain, Node.js/npm, FFmpeg and libmpv. Run `python3 scripts/build.py` on the target OS. The first build downloads and verifies the external tools.

| System | Dependencies and output |
|---|---|
| Linux | Install libmpv development files, `pkg-config`, OpenGL/EGL, X11/Xext or Wayland and a desktop portal. Building the token provider may require Cairo and Pango. `python3 scripts/build.py --install` creates **YT Escritorio** in the app menu; keep `dist/yt-escritorio/` in place. |
| macOS (source builds only) | Xcode command-line tools and Homebrew `mpv ffmpeg cmake node`. Output: `dist/YT Escritorio.app` (ad-hoc signed). The target Mac needs Homebrew libmpv and its dependencies. |
| Windows | Rust MSVC, Visual Studio Build Tools with C++, CMake, FFmpeg and Node on `PATH`. Run `py -3 scripts/build.py`; the script downloads libmpv, verifies its SHA-256 and builds `mpv.lib` for MSVC. The executable and DLLs are in `dist/yt-escritorio/`. To use a different libmpv, put its import library on `LIB` and set `MPV_DLL_DIR` to its DLL directory. |

[Native desktop builds](https://github.com/njua4551-commits/yt-escritorio/actions/workflows/desktop.yml) shows the results of building the executable and running local tests on Linux and Windows.

The desktop executable accepts search text, a URL or a local file. `yt-dlp` updates are SHA-256 checked. The integrity provider runs on demand. Voice search uses local Whisper (the model is downloaded on first use).

**Publishing:** [the release workflow](.github/workflows/desktop-release.yml) publishes three ZIPs and `SHA256SUMS.txt` from a `vX.Y.Z` tag matching `Cargo.toml`. Run `python3 scripts/build.py --archive` to produce the local platform ZIP.

## Verification and limitations

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --release
cargo test --release -- --include-ignored --nocapture  # public network integration
```

- Tested real search and pagination, comments, Shorts, format resolution, video and audio-only playback, offline decoding, persistent progress and scrolling.
- The interface was exercised on Linux. Native builds and offline automated tests passed on Windows and macOS; their interfaces and authenticated writes have not been tested here.
- YouTube determines available formats, captions, thumbnails, chapters and continuations. It does not publish total dislike counts. Private or restricted videos depend on the account, and internal endpoints can change without notice.
- Spanish is the primary UI language. English changes the requested YouTube language and main navigation; some controls remain in Spanish.
- Desktop uses `libmpv2` because the original `mpv` crate expects removed libmpv functions. X11 and Windows use a native child window; Wayland and macOS use the render API.

## Source map

`src/app` handles navigation and tasks; `src/ui` draws the views; `src/api` and `src/extract.rs` fetch data and resolve media. `src/player` is the playback backend. `src/downloads.rs` manages the persistent queue. [`migrations/001_library.sql`](migrations/001_library.sql) defines the ten library tables. Packaging and verified resource downloads live in `scripts/`.
