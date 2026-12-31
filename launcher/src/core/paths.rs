//! Where the launcher keeps its files.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use super::job::Result;

fn local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| {
        std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default().join(".local/share")
    })
}

fn chosen(variable: &str, name: &str) -> PathBuf {
    std::env::var_os(variable).filter(|x| !x.is_empty()).map(PathBuf::from).unwrap_or_else(|| local().join(name))
}

/// LUXLAUNCHER_DATA moves every file of the launcher, which also keeps the tests off real data.
pub fn root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| chosen("LUXLAUNCHER_DATA", "LuxLauncher"))
}

pub fn legacy() -> PathBuf {
    chosen("LUXLAUNCHER_LEGACY_DATA", "KoshLauncher")
}

pub fn minecraft() -> PathBuf {
    root().join("Minecraft")
}
pub fn versions() -> PathBuf {
    minecraft().join("versions")
}
pub fn libraries() -> PathBuf {
    minecraft().join("libraries")
}
pub fn instances() -> PathBuf {
    root().join("Instances")
}
pub fn cache() -> PathBuf {
    root().join("Cache")
}

/// The files of a version: `versions/<id>/<id>.<extension>`.
pub fn version_file(id: &str, extension: &str) -> PathBuf {
    versions().join(id).join(format!("{id}.{extension}"))
}

/// An empty folder that goes away with the value.
pub struct Staging(PathBuf);

impl Staging {
    pub fn new() -> Result<Self> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = root().join("Staging").join(name);
        delete_quietly(&path);
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl std::ops::Deref for Staging {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        delete_quietly(&self.0);
    }
}

pub fn delete_quietly(path: &Path) {
    let _ = if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
}

/// Resolves a name from an archive or a server inside a folder, refusing names that escape it.
pub fn inside(folder: &Path, relative: &str) -> Result<PathBuf> {
    let clean = relative.replace('\\', "/");
    let path = Path::new(&clean);
    let safe = !clean.is_empty()
        && !clean.contains(':')
        && !clean.starts_with('/')
        && path.components().all(|x| matches!(x, Component::Normal(_) | Component::CurDir));
    if !safe {
        return Err("O arquivo contém um caminho inseguro.".into());
    }
    Ok(clean.split('/').filter(|x| !x.is_empty() && *x != ".").fold(folder.to_path_buf(), |path, part| path.join(part)))
}

pub fn parent(path: &Path) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    Ok(())
}

pub fn write_atomically(path: &Path, data: impl AsRef<[u8]>) -> Result<()> {
    parent(path)?;
    let temporary = with_suffix(path, ".tmp");
    fs::write(&temporary, data)?;
    fs::rename(&temporary, path)?;
    Ok(())
}

pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn stem_of(path: &Path) -> String {
    path.file_stem().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Every file under a folder. A folder that does not exist has none.
pub fn walk(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(folder) = pending.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => pending.push(entry.path()),
                Ok(_) => found.push(entry.path()),
                Err(_) => {}
            }
        }
    }
    found.sort();
    found
}

/// What is directly in a folder.
pub fn list(folder: &Path) -> Vec<PathBuf> {
    fs::read_dir(folder).into_iter().flatten().flatten().map(|x| x.path()).collect()
}

/// `path` as archives write it: relative to `folder`, with forward slashes.
pub fn relative(folder: &Path, path: &Path) -> String {
    path.strip_prefix(folder).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Moves a folder, copying when it is on another disk.
pub fn move_folder(from: &Path, to: &Path) -> Result<()> {
    parent(to)?;
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    for file in walk(from) {
        let target = to.join(file.strip_prefix(from).unwrap_or(&file));
        parent(&target)?;
        fs::copy(&file, &target)?;
    }
    delete_quietly(from);
    Ok(())
}
