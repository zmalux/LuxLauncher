//! What the player does with the files of an installation: content on and off, worlds, pictures and logs.

use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use super::catalog::Kind;
use super::content::Known;
use super::installation::{self, Installation};
use super::job::{Job, Result};
use super::{game, paths};

/// The mark that turns a file off.
pub const OFF: &str = ".disabled";

pub fn folder_of(kind: Kind) -> &'static str {
    match kind {
        Kind::ResourcePack => "resourcepacks",
        Kind::Shader => "shaderpacks",
        Kind::World => "saves",
        _ => "mods",
    }
}

/// One mod, texture or shader of an installation, with what Modrinth knows about it.
#[derive(Clone, Debug)]
pub struct Content {
    pub path: PathBuf,
    pub kind: Kind,
    pub known: Option<Known>,
    pub update: Option<Known>,
}

impl Content {
    pub fn new(path: PathBuf, kind: Kind) -> Self {
        Self { path, kind, known: None, update: None }
    }

    pub fn enabled(&self) -> bool {
        !has_end(&self.path, OFF)
    }

    /// File name without the mark that turns it off.
    pub fn file_name(&self) -> String {
        let name = paths::name_of(&self.path);
        if self.enabled() { name } else { name[..name.len() - OFF.len()].into() }
    }

    pub fn title(&self) -> String {
        match &self.known {
            Some(known) => known.title.clone(),
            None => paths::stem_of(Path::new(&self.file_name())),
        }
    }

    pub fn detail(&self) -> String {
        let kind = match self.kind {
            Kind::ResourcePack => "Textura",
            Kind::Shader => "Shader",
            _ => "Mod",
        };
        format!("{kind}, {}", self.known.as_ref().map_or_else(|| self.file_name(), |x| x.version.clone()))
    }
}

fn has_end(path: &Path, end: &str) -> bool {
    path.to_string_lossy().to_lowercase().ends_with(end)
}

pub fn content(item: &Installation) -> Vec<Content> {
    [(Kind::Mod, ".jar"), (Kind::ResourcePack, ".zip"), (Kind::Shader, ".zip")]
        .into_iter()
        .flat_map(|(kind, end)| {
            let mut found: Vec<Content> = paths::list(&item.folder().join(folder_of(kind)))
                .into_iter()
                .filter(|x| x.is_file())
                .map(|x| Content::new(x, kind))
                .filter(|x| x.file_name().to_lowercase().ends_with(end))
                .collect();
            found.sort_by_key(|x| x.file_name().to_lowercase());
            found
        })
        .collect()
}

/// Turns a file on or off. Returns where it is now.
pub fn switch(content: &Content) -> Result<PathBuf> {
    let to = if content.enabled() { paths::with_suffix(&content.path, OFF) } else { content.path.with_file_name(content.file_name()) };
    fs::rename(&content.path, &to)?;
    Ok(to)
}

/// Copies each file to the folder it belongs in, keeping any that is already there. Returns how many were added.
pub fn add(item: &Installation, files: &[PathBuf]) -> Result<usize> {
    let mut added = 0;
    for file in files {
        let Some(kind) = recognise(file).filter(|x| *x != Kind::Mod || item.runs_mods()) else { continue };
        let target = item.folder().join(folder_of(kind)).join(paths::name_of(file));
        if target.exists() || paths::with_suffix(&target, OFF).exists() {
            continue;
        }
        paths::parent(&target)?;
        fs::copy(file, &target)?;
        added += 1;
    }
    Ok(added)
}

/// What a file is, by what it has inside.
pub fn recognise(file: &Path) -> Option<Kind> {
    if has_end(file, ".jar") {
        return Some(Kind::Mod);
    }
    if !has_end(file, ".zip") {
        return None;
    }
    let zip = ZipArchive::new(BufReader::new(File::open(file).ok()?)).ok()?;
    // A shader pack may sit inside a folder of its own.
    if zip.file_names().flatten().any(|x| x.starts_with("shaders/") || x.split('/').nth(1) == Some("shaders")) {
        return Some(Kind::Shader);
    }
    zip.index_for_name("pack.mcmeta").map(|_| Kind::ResourcePack)
}

fn changed(path: &Path) -> SystemTime {
    path.metadata().and_then(|x| x.modified()).unwrap_or(SystemTime::UNIX_EPOCH)
}

#[derive(Clone, Debug)]
pub struct World {
    pub path: PathBuf,
    pub name: String,
    pub picture: Option<PathBuf>,
    pub detail: String,
}

pub fn worlds(item: &Installation) -> Vec<World> {
    let mut found: Vec<(SystemTime, World)> = paths::list(&item.folder().join("saves"))
        .into_iter()
        .filter(|x| x.is_dir())
        .map(|path| {
            let level = path.join("level.dat");
            let when = changed(if level.is_file() { &level } else { &path });
            let picture = Some(path.join("icon.png")).filter(|x| x.is_file());
            (when, World { name: paths::name_of(&path), picture, detail: format!("Aberto em {}", installation::date_and_time(when.into())), path })
        })
        .collect();
    found.sort_by_key(|x| std::cmp::Reverse(x.0));
    found.into_iter().map(|x| x.1).collect()
}

fn newest(item: &Installation, folder: &str, end: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = paths::list(&item.folder().join(folder)).into_iter().filter(|x| has_end(x, end)).collect();
    found.sort_by_key(|x| std::cmp::Reverse(changed(x)));
    found
}

pub fn pictures(item: &Installation) -> Vec<PathBuf> {
    newest(item, "screenshots", ".png")
}

/// Name and path of each log, the newest first.
pub fn logs(item: &Installation) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = newest(item, "launcher-logs", ".log").into_iter().map(|x| (paths::stem_of(&x), x)).collect();
    found.extend(newest(item, "crash-reports", ".txt").into_iter().map(|x| (format!("Erro: {}", paths::stem_of(&x)), x)));
    found.sort_by_key(|x| std::cmp::Reverse(changed(&x.1)));
    found
}

/// The end of a log, which is where a failure shows. The game may still be writing to it.
pub fn read_end(path: &Path, bytes: u64) -> Result<String> {
    let mut file = File::open(path)?;
    let length = file.metadata()?.len();
    let cut = length > bytes;
    if cut {
        file.seek(SeekFrom::Start(length - bytes))?;
    }
    let mut data = Vec::new();
    file.read_to_end(&mut data)?;
    let text = String::from_utf8_lossy(&data);
    Ok(text.lines().skip(usize::from(cut)).map(game::redact).collect::<Vec<_>>().join("\n"))
}

/// Writes files into a new ZIP. The old one stays when something fails.
pub fn write_zip(target: &Path, files: &[(PathBuf, String)], first: Option<(&str, &str)>, job: &Job, text: &str) -> Result<()> {
    let temporary = paths::with_suffix(target, ".tmp");
    let result = (|| {
        let mut zip = ZipWriter::new(BufWriter::new(File::create(&temporary)?));
        let options = SimpleFileOptions::default().large_file(true);
        if let Some((name, content)) = first {
            zip.start_file(name, options)?;
            std::io::Write::write_all(&mut zip, content.as_bytes())?;
        }
        for (index, (path, name)) in files.iter().enumerate() {
            job.check()?;
            zip.start_file(name.as_str(), options)?;
            std::io::copy(&mut BufReader::new(File::open(path)?), &mut zip)?;
            if index % 10 == 0 {
                job.show(&format!("{text}: {index} de {} arquivos", files.len()), index as f64 / files.len() as f64);
            }
        }
        std::io::Write::flush(&mut zip.finish()?)?;
        fs::rename(&temporary, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Saves the worlds as ZIP: all of them, or only the one given.
pub fn backup(item: &Installation, world: Option<&Path>, target: &Path, job: &Job) -> Result<()> {
    let saves = item.folder().join("saves");
    // session.lock is held by an open world and means nothing in a copy.
    let files: Vec<_> = paths::walk(world.unwrap_or(&saves)).into_iter().filter(|x| paths::name_of(x) != "session.lock").map(|x| (x.clone(), paths::relative(&saves, &x))).collect();
    write_zip(target, &files, None, job, &format!("Guardando os mundos de {}", item.name))
}

/// The square picture an installation shows in the lists. Kept small, whatever the player chose.
pub fn save_picture(item: &Installation, data: &[u8]) -> Result<()> {
    const SIZE: u32 = 256;
    let picture = image::load_from_memory(data).map_err(|_| "Esta imagem não pôde ser aberta. Use PNG ou JPG.")?;
    let side = picture.width().min(picture.height());
    let square = picture.crop_imm((picture.width() - side) / 2, (picture.height() - side) / 2, side, side);
    let square = if side > SIZE { square.resize_exact(SIZE, SIZE, image::imageops::FilterType::Triangle) } else { square };
    let mut png = std::io::Cursor::new(Vec::new());
    square.to_rgba8().write_to(&mut png, image::ImageFormat::Png).map_err(|x| x.to_string())?;
    paths::write_atomically(&item.picture(), png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_go_to_their_place_and_back() {
        let folder = std::env::temp_dir().join(format!("lux-files-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let job = Job::quiet();
        let empty = folder.join("empty");
        fs::write(&empty, "x").unwrap();
        let shader = folder.join("shader.zip");
        write_zip(&shader, &[(empty.clone(), "Pack/shaders/a.fsh".into())], None, &job, "").unwrap();
        let texture = folder.join("texture.ZIP");
        write_zip(&texture, &[], Some(("pack.mcmeta", "{}")), &job, "").unwrap();
        assert_eq!((recognise(&shader), recognise(&texture), recognise(&empty), recognise(Path::new("a.JAR"))), (Some(Kind::Shader), Some(Kind::ResourcePack), None, Some(Kind::Mod)));

        let on = folder.join("Mod.jar");
        fs::write(&on, "x").unwrap();
        let mut content = Content::new(on.clone(), Kind::Mod);
        content.path = switch(&content).unwrap();
        assert!(!content.enabled() && content.file_name() == "Mod.jar" && content.title() == "Mod" && !on.exists());
        assert_eq!(switch(&content).unwrap(), on);

        fs::write(&empty, "first\n--accessToken SECRET\nlast").unwrap();
        assert!(!read_end(&empty, 1000).unwrap().contains("SECRET"));
        assert_eq!(read_end(&empty, 6).unwrap(), "last");
        fs::remove_dir_all(folder).unwrap();
    }
}
