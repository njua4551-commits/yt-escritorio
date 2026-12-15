use crate::data::Paths;
use anyhow::{Context, Result, bail, ensure};
use futures_util::StreamExt;
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;
use tokio::io::AsyncWriteExt;

pub mod desktop;

const REPO: &str = "njua4551-commits/yt-escritorio";
pub const DAY: Duration = Duration::from_secs(24 * 60 * 60);
pub const RETRY: Duration = Duration::from_secs(60 * 60);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    digest: Option<String>,
}

fn stable(text: &str) -> Option<Version> {
    Version::parse(text)
        .ok()
        .filter(|v| v.pre.is_empty() && v.build.is_empty())
}

fn latest_stable(releases: Vec<Release>) -> Option<(Version, Release)> {
    releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| Some((stable(r.tag_name.strip_prefix('v')?)?, r)))
        .max_by(|a, b| a.0.cmp(&b.0))
}

// Publishing an older maintenance build can change GitHub's "latest" pointer.
// Compare stable versions before downloading anything, regardless of API order.
async fn latest(client: &reqwest::Client) -> Result<(Version, Release)> {
    let mut best = None;
    for page in 1.. {
        let response = client
            .get(format!("https://api.github.com/repos/{REPO}/releases"))
            .query(&[("per_page", 100), ("page", page)])
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .send()
            .await?
            .error_for_status()?;
        let more = response
            .headers()
            .get(reqwest::header::LINK)
            .and_then(|h| h.to_str().ok())
            .is_some_and(|links| links.contains("rel=\"next\""));
        if let Some(candidate) = latest_stable(response.json().await?)
            && best.as_ref().is_none_or(|(v, _)| candidate.0 > *v)
        {
            best = Some(candidate);
        }
        if !more {
            break;
        }
    }
    best.context("GitHub no publicó una versión estable reconocible")
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Cached,
    Automatic,
    Manual,
}

// Share the lock across app instances. A partial download never becomes installable.
pub async fn check(
    paths: Paths,
    client: reqwest::Client,
    mode: Check,
    progress: Arc<AtomicU8>,
) -> Result<Checked> {
    let dir = desktop::directory(&paths);
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("lock"))?;
    match fs2::FileExt::try_lock_exclusive(&lock) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
            bail!("Otra ventana está buscando actualizaciones.")
        }
        Err(e) => return Err(e.into()),
    }
    let installed = desktop::installed()?;
    let pending = desktop::pending(&dir, &installed)?;
    if mode == Check::Cached {
        return Ok(Checked {
            ready: pending,
            next: Duration::ZERO,
        });
    }
    let stamp = dir.join("comprobado");
    // Once a downloaded version starts, recheck instead of inheriting the
    // previous executable's daily cache.
    let stamp_for =
        |ready: Option<&Version>| format!("{installed}:{}", ready.unwrap_or(&installed));
    if mode == Check::Automatic
        && fs::read_to_string(&stamp).ok().as_deref() == Some(&stamp_for(pending.as_ref()))
        && let Some(age) = fs::metadata(&stamp)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .filter(|age| *age < DAY)
    {
        return Ok(Checked {
            ready: pending,
            next: DAY - age,
        });
    }
    let result = async {
        let (version, release) = latest(&client).await?;
        if version <= *pending.as_ref().unwrap_or(&installed) {
            return Ok(pending.clone());
        }
        let name = desktop::asset();
        let asset = release
            .assets
            .iter()
            .find(|a| a.name == name)
            .context("Todavía no hay una actualización publicada para esta arquitectura.")?;
        let url = format!("https://github.com/{REPO}/releases/download/v{version}/{name}");
        let tmp = download(&client, &url, asset, &dir, &progress).await?;
        progress.store(102, Ordering::Relaxed);
        let path = dir.clone();
        tokio::task::spawn_blocking(move || desktop::stage(tmp, &path, &version)).await?
    }
    .await;
    match result {
        Ok(ready) => {
            fs::write(stamp, stamp_for(ready.as_ref()))?;
            Ok(Checked { ready, next: DAY })
        }
        // A downloaded update remains available without a network connection.
        Err(_) if mode == Check::Automatic && pending.is_some() => Ok(Checked {
            ready: pending,
            next: RETRY,
        }),
        Err(e) => Err(e).context("No se pudo comprobar o descargar la última versión estable"),
    }
}

pub struct Checked {
    pub ready: Option<Version>,
    pub next: Duration,
}

async fn download(
    client: &reqwest::Client,
    url: &str,
    asset: &Asset,
    dir: &Path,
    progress: &AtomicU8,
) -> Result<NamedTempFile> {
    let hash = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .context("GitHub no proporcionó la suma SHA-256 del archivo.")?;
    ensure!(
        asset.size > 0 && asset.size <= 1024 * 1024 * 1024,
        "Tamaño de actualización no válido"
    );
    let tmp = tempfile::Builder::new().suffix(".zip").tempfile_in(dir)?;
    let mut file = tokio::fs::File::from_std(tmp.reopen()?);
    let mut stream = client
        .get(url)
        .timeout(Duration::from_secs(900))
        .send()
        .await?
        .error_for_status()?
        .bytes_stream();
    let mut digest = Sha256::new();
    let mut size = 0u64;
    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        size += bytes.len() as u64;
        ensure!(size <= asset.size, "La descarga excede el tamaño publicado");
        digest.update(&bytes);
        file.write_all(&bytes).await?;
        progress.store((size * 100 / asset.size) as u8 + 1, Ordering::Relaxed);
    }
    ensure!(
        size == asset.size && format!("{:x}", digest.finalize()).eq_ignore_ascii_case(hash),
        "La actualización no coincide con el archivo publicado. Se descartó la descarga."
    );
    file.sync_all().await?;
    Ok(tmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    #[test]
    fn skip_intermediate_releases_even_when_a_backport_was_published_last() {
        let releases = [
            ("v0.1.9", false, false),
            ("v0.2.1", true, false),
            ("v0.2.0", false, true),
            ("v0.2.0-rc.1", false, false),
            ("v../0.3.0", false, false),
            ("v0.1.20", false, false),
            ("v0.1.10", false, false),
        ]
        .into_iter()
        .map(|(tag, draft, prerelease)| Release {
            tag_name: tag.into(),
            draft,
            prerelease,
            assets: vec![],
        })
        .collect();
        let (target, release) = latest_stable(releases).unwrap();
        assert_eq!(target, Version::new(0, 1, 20));
        assert_eq!(release.tag_name, "v0.1.20");
    }

    #[tokio::test]
    async fn incomplete_or_changed_downloads_never_leave_an_installer() -> Result<()> {
        let source = include_bytes!("../../Cargo.toml");
        let server = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let url = format!("http://{}", server.local_addr()?);
        let writer = tokio::spawn(async move {
            for length in [source.len(), source.len() - 1, source.len()] {
                let (mut stream, _) = server.accept().await?;
                let mut request = [0u8; 1024];
                let received = stream.read(&mut request).await?;
                assert!(request[..received].starts_with(b"GET "));
                stream.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n").as_bytes()).await?;
                stream.write_all(&source[..length]).await?;
            }
            io::Result::Ok(())
        });
        let mut asset = Asset {
            name: "Cargo.toml".into(),
            size: source.len() as u64,
            digest: Some(format!("sha256:{:x}", Sha256::digest(source))),
        };
        let temp = tempfile::tempdir()?;
        let client = reqwest::Client::builder().no_proxy().build()?;
        let progress = AtomicU8::new(0);
        let good = download(&client, &url, &asset, temp.path(), &progress).await?;
        assert_eq!(fs::read(good.path())?, source);
        drop(good);
        assert!(
            download(&client, &url, &asset, temp.path(), &progress)
                .await
                .is_err()
        );
        asset.digest = Some(format!("sha256:{}", "0".repeat(64)));
        assert!(
            download(&client, &url, &asset, temp.path(), &progress)
                .await
                .is_err()
        );
        assert_eq!(fs::read_dir(temp.path())?.count(), 0);
        writer.await??;
        Ok(())
    }
}
