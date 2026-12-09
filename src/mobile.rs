#![cfg(target_os = "android")]
mod account;
mod android;
mod api;
mod app;
mod data;
mod db;
mod downloads;
mod extract;
mod images;
#[path = "android/player.rs"]
mod player;
#[path = "android/resources.rs"]
mod resources;
mod ui;
mod updates;

#[unsafe(no_mangle)]
fn android_main(activity: winit::platform::android::activity::AndroidApp) {
    if let Err(e) = android::attach(&activity).and_then(|()| run(activity)) {
        let _ = android::call("fatal", &format!("{e:#}"));
    }
    android::detach();
}
fn run(activity: winit::platform::android::activity::AndroidApp) -> anyhow::Result<()> {
    let paths = data::Paths::discover()?;
    let db = db::Db::open(&paths.db)?;
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let options = eframe::NativeOptions {
        android_app: Some(activity),
        renderer: eframe::Renderer::Glow,
        run_and_return: false,
        ..Default::default()
    };
    eframe::run_native(
        "YT Escritorio",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, paths, db, rt)?))),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))
}
