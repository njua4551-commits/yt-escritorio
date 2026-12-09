use anyhow::{Context, Result, ensure};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::{Component, Path},
};

/// Unpack a verified native package into an empty staging directory.
pub fn extract(archive: File, dest: &Path, root: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(archive)?;
    let mut total = 0u64;
    for i in 0..zip.len() {
        let mut item = zip.by_index(i)?;
        let name = item
            .enclosed_name()
            .context("Ruta no válida en el paquete")?;
        ensure!(
            name.starts_with(root)
                && name.components().all(|c| matches!(c, Component::Normal(_)))
                && !item.is_symlink(),
            "Archivo no válido en el paquete"
        );
        let path = dest.join(name);
        if item.is_dir() {
            fs::create_dir_all(path)?;
            continue;
        }
        let size = item.size();
        total = total
            .checked_add(size)
            .context("Paquete demasiado grande")?;
        ensure!(total <= 2 * 1024 * 1024 * 1024, "Paquete demasiado grande");
        fs::create_dir_all(path.parent().context("Archivo sin carpeta")?)?;
        let mut output = File::create_new(&path)?;
        ensure!(
            io::copy(&mut (&mut item).take(size + 1), &mut output)? == size,
            "Archivo incompleto en el paquete"
        );
        #[cfg(unix)]
        if item.unix_mode().unwrap_or_default() & 0o111 != 0 {
            use std::os::unix::fs::PermissionsExt;
            output.set_permissions(fs::Permissions::from_mode(0o755))?;
        }
    }
    Ok(())
}
