#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod account;
mod api;
mod app;
mod archive;
mod data;
mod db;
mod diag;
mod downloads;
mod extract;
mod images;
mod player;
mod resources;
mod ui;
mod updates;
#[cfg(test)]
mod verification;

use anyhow::{Result, anyhow};
use eframe::egui;

fn main() -> Result<()> {
    let open = std::env::args_os().nth(1);
    if open.as_deref() == Some(std::ffi::OsStr::new("--package-version")) {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let paths = data::Paths::discover()?;
    let running_bundle = updates::desktop::launch(&paths)?;
    if running_bundle.forwarded {
        return Ok(());
    }
    if open.as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    let db = db::Db::open(&paths.db)?;
    diag::init(&paths.db);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(3)
        .enable_all()
        .build()?;
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Glow,
        // A hidden Wayland surface may never receive a presentation callback.
        // Don't let eglSwapBuffers block compositor pings or playback events.
        #[cfg(target_os = "linux")]
        vsync: !["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
            .iter()
            .any(|key| std::env::var_os(key).is_some_and(|v| !v.is_empty())),
        viewport: egui::ViewportBuilder::default()
            .with_title("YT Escritorio")
            .with_app_id("yt-escritorio")
            .with_inner_size([1280., 800.])
            .with_min_inner_size([640., 420.])
            .with_decorations(false),
        ..Default::default()
    };
    eframe::run_native(
        "YT Escritorio",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc, paths, db, runtime)?;
            if let Some(arg) = open {
                let path = std::path::PathBuf::from(&arg);
                if path.is_file() {
                    let path = path.canonicalize()?;
                    let path = path.to_string_lossy().to_string();
                    let item = downloads::rows(&app.db)?
                        .into_iter()
                        .find(|d| d.file.as_deref() == Some(&path))
                        .map(|d| d.card);
                    let card = item.unwrap_or_else(|| {
                        data::Card::local(
                            path.clone(),
                            std::path::Path::new(&path)
                                .file_stem()
                                .unwrap_or_default()
                                .to_string_lossy()
                                .into(),
                        )
                    });
                    app.open_video(card, Some(path));
                } else {
                    app.search(arg.to_string_lossy().into());
                }
            }
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| anyhow!("{e}"))
}
