use crate::{
    android,
    data::{Paths, Settings},
};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{io::Write, path::PathBuf};
use tokio::process::Command;

pub fn ytdlp(p: &Paths) -> Result<Command> {
    // Se llama en el ejecutor de red: la primera extracción descomprime Python una sola vez.
    let base = PathBuf::from(android::call("extractor", "")?);
    let native = android::path("native")?;
    let python = base.join("packages/python/usr");
    let mut c = Command::new(native.join("libpython.so"));
    c.kill_on_drop(true)
        .arg(p.tools.join("yt-dlp"))
        .args([
            "--ignore-config",
            "--no-color",
            "--no-cache-dir",
            "--socket-timeout",
            "15",
            "--retries",
            "2",
            "--js-runtimes",
        ])
        .arg(format!("quickjs:{}", native.join("libqjs.so").display()))
        .arg("--ffmpeg-location")
        .arg(native.join("libffmpeg.so"))
        .env(
            "LD_LIBRARY_PATH",
            format!(
                "{}:{}",
                python.join("lib").display(),
                base.join("packages/ffmpeg/usr/lib").display()
            ),
        )
        .env("SSL_CERT_FILE", python.join("etc/tls/cert.pem"))
        .env("PYTHONHOME", &python)
        .env("HOME", &p.tools)
        .env("TMPDIR", android::path("cache")?);
    Ok(c)
}
pub fn session_args(c: &mut Command, _: &str, p: &Paths) {
    c.arg("--cookies").arg(p.tools.join("session.txt"));
}
pub async fn update(p: &Paths, http: &reqwest::Client) -> Result<String> {
    let rel: serde_json::Value = http
        .get("https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let tag = rel["tag_name"]
        .as_str()
        .context("Falta la versión publicada")?;
    let base = format!("https://github.com/yt-dlp/yt-dlp/releases/download/{tag}");
    let sums = http
        .get(format!("{base}/SHA2-256SUMS"))
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    let hash = sums
        .lines()
        .find_map(|s| s.split_once("  ").filter(|(_, n)| *n == "yt-dlp"))
        .context("Falta checksum de yt-dlp")?
        .0;
    let path = p.tools.join("yt-dlp");
    android::call("extractorAsset", "")?;
    if !tokio::fs::read(&path)
        .await
        .is_ok_and(|b| format!("{:x}", Sha256::digest(b)) == hash)
    {
        let bytes = http
            .get(format!("{base}/yt-dlp"))
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        ensure!(
            format!("{:x}", Sha256::digest(&bytes)) == hash,
            "La suma de yt-dlp no coincide"
        );
        let mut tmp = tempfile::NamedTempFile::new_in(&p.tools)?;
        tmp.write_all(&bytes)?;
        tmp.persist(path)?;
    }
    Ok(format!("yt-dlp {tag}"))
}
pub async fn dictate(_: &Paths, _: &reqwest::Client, _: &Settings) -> Result<String> {
    tokio::task::spawn_blocking(|| android::call("dictate", "")).await?
}
