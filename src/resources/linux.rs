use super::*;
use std::{
    collections::HashMap,
    fs::{self, File},
    io::{self, Seek},
    sync::{LazyLock, Mutex},
};

// Hold the directory lock while this instance can still have a download using it.
static IN_USE: LazyLock<Mutex<HashMap<PathBuf, File>>> = LazyLock::new(Mutex::default);

pub(super) fn runtime(paths: &Paths, package: &Path) -> Result<PathBuf> {
    let mut zip = File::open(package)?;
    let mut digest = Sha256::new();
    io::copy(&mut zip, &mut digest)?;
    let cache = paths.cache.with_file_name("extractores");
    let dir = cache.join(format!("{:x}", digest.finalize()));
    let name = asset()
        .strip_suffix(".zip")
        .context("Paquete de yt-dlp no válido")?;
    let bin = dir.join(name);
    let mut held = IN_USE.lock().unwrap_or_else(|e| e.into_inner());
    if held.contains_key(&dir) && bin.is_file() {
        return Ok(bin);
    }
    fs::create_dir_all(&cache)?;
    let installing = File::open(&cache)?;
    fs2::FileExt::lock_exclusive(&installing)?;
    if !bin.is_file() {
        let staged = tempfile::tempdir_in(&cache)?;
        zip.rewind()?;
        crate::archive::extract(zip, staged.path(), Path::new(""))?;
        ensure!(
            staged.path().join(name).is_file(),
            "El paquete no contiene {name}"
        );
        fs::rename(staged.path(), &dir)?;
    }
    let lock = File::open(&dir)?;
    fs2::FileExt::lock_shared(&lock)?;
    held.insert(dir.clone(), lock);
    for entry in fs::read_dir(cache)?.flatten() {
        let name = entry.file_name();
        if name.as_encoded_bytes().len() == 64
            && name.as_encoded_bytes().iter().all(u8::is_ascii_hexdigit)
            && !held.contains_key(&entry.path())
            && entry.file_type().is_ok_and(|t| t.is_dir())
            && let Ok(old) = File::open(entry.path())
            && fs2::FileExt::try_lock_exclusive(&old).is_ok()
        {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
    Ok(bin)
}
