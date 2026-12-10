use crate::data::Paths;
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::{
    path::{Path, PathBuf},
    time::Duration,
};
use tokio::process::Command;

#[cfg(target_os = "linux")]
mod linux;

pub fn command(bin: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut c = Command::new(bin);
    c.kill_on_drop(true);
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    c
}
fn executable() -> &'static str {
    if cfg!(windows) {
        "yt-dlp.exe"
    } else {
        "yt-dlp"
    }
}
fn asset() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "aarch64") => "yt-dlp_arm64.exe",
        ("windows", _) => "yt-dlp.exe",
        ("macos", _) => "yt-dlp_macos",
        ("linux", "aarch64") => "yt-dlp_linux_aarch64.zip",
        ("linux", _) => "yt-dlp_linux.zip",
        (_, "aarch64") => "yt-dlp_linux_aarch64",
        _ => "yt-dlp_linux",
    }
}
fn package_name() -> &'static str {
    if cfg!(target_os = "linux") {
        "yt-dlp.zip"
    } else {
        executable()
    }
}
fn locate(p: &Paths, name: &str) -> Option<PathBuf> {
    let updated = p.tools.join(name);
    if updated.is_file() {
        Some(updated)
    } else {
        sidecar_resource(name).filter(|path| path.is_file())
    }
}
fn sidecar(p: &Paths) -> Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(zip) = locate(p, package_name()) {
        return linux::runtime(p, &zip);
    }
    Ok(locate(p, executable()).unwrap_or_else(|| executable().into()))
}
pub fn ytdlp(p: &Paths) -> Result<Command> {
    let mut c = command(sidecar(p)?);
    c.args([
        "--ignore-config",
        "--no-mark-watched",
        "--no-color",
        "--socket-timeout",
        "15",
        "--retries",
        "2",
        "--extractor-retries",
        "1",
        "--js-runtimes",
        "node",
    ]);
    let plugins = p.tools.join("plugins");
    if plugins.is_dir() {
        c.arg("--plugin-dirs").arg(&plugins);
    }
    if !plugins.join("bgutil-ytdlp-pot-provider.zip").is_file()
        && let Some(dir) = sidecar_resource("plugins")
    {
        c.arg("--plugin-dirs").arg(dir);
    }
    if let Some(dir) = sidecar_resource("bgutil/bgutil-ytdlp-pot-provider-2.0.2/server") {
        c.args([
            "--extractor-args",
            &format!("youtubepot-bgutilscript:server_home={}", dir.display()),
        ]);
    }
    if let Some(ff) = sidecar_resource(if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    }) {
        c.arg("--ffmpeg-location").arg(ff);
    }
    Ok(c)
}
pub fn session_args(c: &mut Command, browser: &str, _: &Paths) {
    c.args(["--cookies-from-browser", browser]);
}
pub fn sidecar_resource(name: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    [
        parent.join("resources/bin"),
        parent.join("../Resources/bin"),
        Path::new(env!("CARGO_MANIFEST_DIR")).join("resources/bin"),
    ]
    .into_iter()
    .map(|p| p.join(name))
    .find(|p| p.exists())
}
pub async fn update(p: &Paths, client: &reqwest::Client) -> Result<String> {
    let release: serde_json::Value = client
        .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let tag = release["tag_name"]
        .as_str()
        .context("Release sin versión")?;
    let file = asset();
    let base = format!("https://github.com/yt-dlp/yt-dlp/releases/download/{tag}");
    let sums = client
        .get(format!("{base}/SHA2-256SUMS"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let hash = sums
        .lines()
        .filter_map(|s| s.split_once(char::is_whitespace))
        .find(|(_, n)| n.trim().trim_start_matches('*') == file)
        .context("No se encontró la firma SHA-256 del recurso")?
        .0;
    let current = locate(p, package_name()).unwrap_or_else(|| package_name().into());
    let sum = tokio::task::spawn_blocking(move || -> std::io::Result<_> {
        let mut f = std::fs::File::open(current)?;
        let mut digest = Sha256::new();
        std::io::copy(&mut f, &mut digest)?;
        Ok(format!("{:x}", digest.finalize()))
    })
    .await?;
    if sum.as_deref().is_ok_and(|s| s == hash) {
        return Ok(format!("yt-dlp {tag}"));
    }
    verified_install(
        client,
        &format!("{base}/{file}"),
        hash,
        &p.tools.join(package_name()),
        !cfg!(target_os = "linux"),
    )
    .await?;
    Ok(format!("yt-dlp {tag}"))
}
async fn verified_install(
    client: &reqwest::Client,
    url: &str,
    hash: &str,
    to: &Path,
    exec: bool,
) -> Result<()> {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let dir = to.parent().context("Destino inválido")?;
    tokio::fs::create_dir_all(dir).await?;
    let tmp = tempfile::NamedTempFile::new_in(dir)?;
    let mut f = tokio::fs::File::from_std(tmp.reopen()?);
    let mut stream = client
        .get(url)
        .timeout(Duration::from_secs(150))
        .send()
        .await?
        .error_for_status()?
        .bytes_stream();
    let mut digest = Sha256::new();
    while let Some(bytes) = stream.next().await {
        let chunk = bytes?;
        digest.update(&chunk);
        f.write_all(&chunk).await?;
    }
    f.sync_all().await?;
    drop(f);
    ensure!(
        format!("{:x}", digest.finalize()) == hash,
        "Descarga descartada: SHA-256 incorrecto"
    );
    #[cfg(unix)]
    if exec {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o755))?;
    }
    #[cfg(not(unix))]
    let _ = exec;
    tmp.persist(to)?;
    Ok(())
}
pub async fn provider(p: &Paths, client: &reqwest::Client) -> Result<String> {
    let release: serde_json::Value = client
        .get("https://api.github.com/repos/Brainicism/bgutil-ytdlp-pot-provider/releases/latest")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let a = release["assets"]
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|v| v["name"] == "bgutil-ytdlp-pot-provider.zip")
        })
        .context("No se encontró el complemento")?;
    let dest = p.tools.join("plugins/bgutil-ytdlp-pot-provider.zip");
    verified_install(
        client,
        a["browser_download_url"]
            .as_str()
            .context("Release inválido")?,
        a["digest"]
            .as_str()
            .and_then(|s| s.strip_prefix("sha256:"))
            .context("Falta el hash del complemento")?,
        &dest,
        false,
    )
    .await?;
    if sidecar_resource("bgutil/bgutil-ytdlp-pot-provider-2.0.2/server/build/generate_once.js")
        .is_some()
    {
        return Ok("Proveedor local de integridad instalado (Node.js)".into());
    }
    if client
        .get("http://127.0.0.1:4416/ping")
        .timeout(Duration::from_secs(2))
        .send()
        .await
        .is_ok_and(|r| r.status().is_success())
    {
        return Ok("Proveedor de integridad disponible".into());
    }
    let tag = release["tag_name"]
        .as_str()
        .context("Versión del proveedor desconocida")?
        .trim_start_matches('v');
    let out=command("docker").args(["run","--detach","--init","--name","yt-escritorio-pot","-p","127.0.0.1:4416:4416",&format!("brainicism/bgutil-ytdlp-pot-provider:{tag}")]).output().await.context("Complemento instalado. Para el servicio local hace falta Docker, o un proveedor en localhost:4416")?;
    if !out.status.success()
        && !command("docker")
            .args(["start", "yt-escritorio-pot"])
            .status()
            .await?
            .success()
    {
        bail!(
            "No se pudo iniciar el servicio local: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok("Proveedor de integridad instalado en localhost:4416".into())
}
pub async fn dictate(
    p: &Paths,
    http: &reqwest::Client,
    s: &crate::data::Settings,
) -> Result<String> {
    let bin = if cfg!(windows) {
        "whisper-cli.exe"
    } else {
        "whisper-cli"
    };
    let cli = sidecar_resource(bin).unwrap_or_else(|| bin.into());
    ensure!(
        command(&cli).arg("--help").output().await.is_ok(),
        "Instalá whisper-cli o empaquetalo con scripts/native_resources.py"
    );
    let model = if s.whisper_model.as_os_str().is_empty() {
        p.tools.join("ggml-tiny.bin")
    } else {
        s.whisper_model.clone()
    };
    if !model.is_file() {
        ensure!(
            s.whisper_model.as_os_str().is_empty(),
            "No existe el modelo elegido"
        );
        verified_install(
            http,
            "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-tiny.bin",
            "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21",
            &model,
            false,
        )
        .await?;
    }
    let temp = tempfile::tempdir()?;
    let wav = temp.path().join("voz.wav");
    let ff = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let ff = sidecar_resource(ff).unwrap_or_else(|| ff.into());
    let mut cmd = command(&ff);
    cmd.args(["-nostdin", "-hide_banner", "-loglevel", "error"]);
    #[cfg(target_os = "linux")]
    cmd.args(["-f", "pulse", "-i", "default"]);
    #[cfg(target_os = "macos")]
    cmd.args(["-f", "avfoundation", "-i", ":0"]);
    #[cfg(windows)]
    {
        let dev = command(&ff)
            .args(["-list_devices", "true", "-f", "dshow", "-i", "dummy"])
            .output()
            .await?;
        let text = String::from_utf8_lossy(&dev.stderr);
        let mic = text
            .lines()
            .filter(|l| l.contains("(audio)"))
            .find_map(|l| l.split('"').nth(1))
            .context("No se encontró un micrófono")?;
        cmd.args(["-f", "dshow", "-i", &format!("audio={mic}")]);
    }
    let out = tokio::time::timeout(
        Duration::from_secs(15),
        cmd.args(["-t", "6", "-ac", "1", "-ar", "16000", "-y"])
            .arg(&wav)
            .output(),
    )
    .await??;
    ensure!(
        out.status.success(),
        "No se pudo grabar el micrófono: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let out = tokio::time::timeout(
        Duration::from_secs(90),
        command(cli)
            .arg("-m")
            .arg(model)
            .arg("-f")
            .arg(wav)
            .args(["-l", &s.lang, "-nt", "-np"])
            .output(),
    )
    .await??;
    ensure!(out.status.success(), "Whisper no pudo transcribir el audio");
    let q = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    ensure!(!q.is_empty(), "No se detectó voz");
    Ok(q)
}
