use super::*;
use std::{env, fs::File, process::Command};

pub(super) fn directory(paths: &Paths) -> PathBuf {
    paths.db.with_file_name("actualizaciones").join(format!(
        "{}-{}",
        env::consts::OS,
        env::consts::ARCH
    ))
}

pub(super) fn asset() -> String {
    format!(
        "YT-Escritorio-{}-{}.zip",
        env::consts::OS,
        env::consts::ARCH
    )
}

pub(super) fn installed() -> Result<Version> {
    Ok(Version::parse(env!("CARGO_PKG_VERSION"))?)
}

fn binary() -> &'static Path {
    Path::new(if cfg!(windows) {
        "yt-escritorio/yt-escritorio.exe"
    } else if cfg!(target_os = "macos") {
        "YT Escritorio.app/Contents/MacOS/yt-escritorio"
    } else {
        "yt-escritorio/yt-escritorio"
    })
}

fn bundles(dir: &Path) -> impl Iterator<Item = (Version, PathBuf)> {
    fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let version = stable(entry.file_name().to_str()?)?;
            let path = entry.path();
            (entry.file_type().ok()?.is_dir()
                && path.join("en-uso").is_file()
                && path.join(binary()).is_file())
            .then_some((version, path))
        })
}

pub(super) fn pending(dir: &Path, current: &Version) -> Result<Option<Version>> {
    Ok(bundles(dir)
        .filter_map(|(v, _)| (v > *current).then_some(v))
        .max())
}

pub struct Launch {
    pub forwarded: bool,
    _in_use: Option<File>,
}

// Keep the original launcher valid even on Windows, where running executables are locked.
pub fn launch(paths: &Paths) -> Result<Launch> {
    let dir = directory(paths);
    let current = installed()?;
    let mut launch = Launch {
        forwarded: false,
        _in_use: None,
    };
    if let Some(version) = pending(&dir, &current)? {
        let mut command = Command::new(dir.join(version.to_string()).join(binary()));
        command.args(env::args_os().skip(1));
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            eprintln!(
                "No se pudo abrir YT Escritorio {version}: {}",
                command.exec()
            );
        }
        #[cfg(windows)]
        match command.spawn() {
            Ok(_) => {
                launch.forwarded = true;
                return Ok(launch);
            }
            Err(e) => eprintln!("No se pudo abrir YT Escritorio {version}: {e}"),
        }
    }
    let bundle = dir.join(current.to_string());
    if env::current_exe().ok().as_deref() == Some(bundle.join(binary()).as_path()) {
        let lock = File::open(bundle.join("en-uso"))?;
        fs2::FileExt::lock_shared(&lock)?;
        launch._in_use = Some(lock);
    }
    Ok(launch)
}

pub(super) fn stage(tmp: NamedTempFile, dir: &Path, version: &Version) -> Result<Option<Version>> {
    let staging = tempfile::tempdir_in(dir)?;
    let root = Path::new(binary().iter().next().unwrap());
    crate::archive::extract(tmp.reopen()?, staging.path(), root)?;
    // Check the actual executable and native libraries before selecting this bundle.
    let mut command = Command::new(staging.path().join(binary()));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let probe = command
        .arg("--package-version")
        .output()
        .context("El paquete no se puede ejecutar en este equipo")?;
    ensure!(
        probe.status.success()
            && String::from_utf8_lossy(&probe.stdout).trim() == version.to_string(),
        "La versión descargada no es compatible con este equipo."
    );
    File::create_new(staging.path().join("en-uso"))?;
    fs::rename(staging.path(), dir.join(version.to_string()))?;
    let current = installed()?;
    for (_, path) in bundles(dir).filter(|(v, _)| *v < current) {
        if let Ok(lock) = File::open(path.join("en-uso"))
            && fs2::FileExt::try_lock_exclusive(&lock).is_ok()
        {
            let _ = fs::remove_dir_all(path);
        }
    }
    Ok(Some(version.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launcher_skips_older_downloads_and_incomplete_bundles() -> Result<()> {
        let dir = tempfile::tempdir()?;
        for name in ["0.1.9", "0.1.20", "0.1.11", "0.1.21", "0.2.0-beta.1"] {
            let bundle = dir.path().join(name);
            let exe = bundle.join(binary());
            fs::create_dir_all(exe.parent().unwrap())?;
            File::create(exe)?;
            if name != "0.1.21" {
                File::create(bundle.join("en-uso"))?;
            }
        }
        let newest = Version::new(0, 1, 20);
        assert_eq!(
            pending(dir.path(), &Version::new(0, 1, 8))?,
            Some(newest.clone())
        );
        assert_eq!(pending(dir.path(), &newest)?, None);
        assert_eq!(pending(dir.path(), &Version::new(1, 0, 0))?, None);
        Ok(())
    }
}
