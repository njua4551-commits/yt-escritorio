use super::*;
use crate::android;

pub(super) fn directory(paths: &Paths) -> PathBuf {
    paths.cache.with_file_name("actualizaciones")
}

pub(super) fn asset() -> String {
    let abi = match std::env::consts::ARCH {
        "aarch64" => "arm64-v8a",
        "arm" => "armeabi-v7a",
        arch => arch,
    };
    format!("YT-Escritorio-{abi}.apk")
}

pub(super) fn installed() -> Result<Version> {
    Ok(Version::parse(&android::call("appVersion", "")?)?)
}

pub(super) fn pending(dir: &Path, current: &Version) -> Result<Option<Version>> {
    let path = dir.join("actualizacion.apk");
    if !path.is_file() {
        return Ok(None);
    }
    let info = android::call("apkVersion", &path.to_string_lossy());
    if let Ok(name) = info
        && let Some(v) = stable(&name)
        && v > *current
    {
        return Ok(Some(v));
    }
    fs::remove_file(path)?;
    Ok(None)
}

pub(super) fn stage(tmp: NamedTempFile, dir: &Path, version: &Version) -> Result<Option<Version>> {
    let name = android::call("apkVersion", &tmp.path().to_string_lossy())?;
    ensure!(
        stable(&name).as_ref() == Some(version),
        "La versión del APK no coincide con la publicada."
    );
    tmp.persist(dir.join("actualizacion.apk"))?;
    Ok(Some(version.clone()))
}
