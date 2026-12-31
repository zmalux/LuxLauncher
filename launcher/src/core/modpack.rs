//! Turns a Modrinth (.mrpack) or CurseForge modpack into an installation of its own, and saves an installation as .mrpack.

use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use zip::ZipArchive;

use super::catalog::{self, Kind, Project, Source};
use super::content::{self, Known};
use super::files::{self, Content, OFF};
use super::http::{self, Hash, Item};
use super::installation::{self, Installation, Loader};
use super::job::{Job, Result};
use super::{loaders, paths, rust_game};

type Zip = ZipArchive<BufReader<File>>;

/// The only servers the format lets a pack download from.
const HOSTS: [&str; 4] = ["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com"];

#[derive(Debug, Default, PartialEq)]
struct Pack {
    name: String,
    minecraft: String,
    loader: Loader,
    edition: Option<String>,
    files: Vec<PackFile>,
    overrides: Vec<String>,
}

#[derive(Debug, PartialEq)]
struct PackFile {
    path: String,
    url: String,
    hash: Hash,
    size: u64,
}

pub fn install(source: Source, project: &Project, minecraft: Option<&str>, job: &Job) -> Result<Installation> {
    let staging = paths::Staging::new()?;
    let file = catalog::file_of(source, &project.id, Kind::Modpack, minecraft, None)?;
    let archive = catalog::download(&file, &staging, job, &format!("Baixando {}", project.name))?;
    let item = install_file(&archive, Some(&project.name), job)?;
    // The project's own picture. A modpack without one keeps the drawing of its loader.
    if let Some(picture) = project.icon.as_deref().and_then(|x| http::bytes(x).ok()) {
        let _ = files::save_picture(&item, &picture);
    }
    Ok(item)
}

pub fn install_file(archive: &Path, name: Option<&str>, job: &Job) -> Result<Installation> {
    let unknown = "Este arquivo não é um modpack do Modrinth nem do CurseForge.";
    let mut zip = ZipArchive::new(BufReader::new(File::open(archive)?)).map_err(|_| unknown)?;
    let pack = if let Some(index) = read(&mut zip, "modrinth.index.json")? {
        read_modrinth(&index)?
    } else if let Some(manifest) = read(&mut zip, "manifest.json")? {
        read_curseforge(&manifest, job)?
    } else {
        return Err(unknown.into());
    };
    let profile = if matches!(pack.loader, Loader::Vanilla | Loader::Rust) { pack.minecraft.clone() } else { loaders::install(pack.loader, &pack.minecraft, pack.edition.as_deref(), job)? };
    let staging = paths::Staging::new()?;
    let items: Vec<Item> = pack
        .files
        .into_iter()
        .map(|x| Ok(Item { target: paths::inside(&staging, &x.path)?, url: x.url, hash: x.hash, size: x.size }))
        .collect::<Result<_>>()?;
    http::download_all(&items, job, "Baixando o modpack")?;
    for prefix in &pack.overrides {
        extract(&mut zip, prefix, &staging)?;
    }
    // Registered only now, so a failed download never leaves half a modpack on the list.
    let item = installation::add(name.unwrap_or(&pack.name), &profile, &pack.minecraft, pack.loader, "release")?;
    fs::remove_dir(item.folder())?;
    paths::move_folder(&staging, &item.folder())?;
    fs::create_dir_all(item.folder())?;
    Ok(item)
}

fn read(zip: &mut Zip, name: &str) -> Result<Option<Value>> {
    if zip.index_for_name(name).is_none() {
        return Ok(None);
    }
    let mut data = Vec::new();
    zip.by_name(name)?.read_to_end(&mut data)?;
    Ok(Some(serde_json::from_slice(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&data))?))
}

/// What a pack for Minecraft in Rust asks for, and the edition of its files that this launcher reads.
const RUST: (&str, &str) = ("luxlauncher-rust", "1");

const NEEDS: [(&str, Loader); 4] = [("fabric-loader", Loader::Fabric), ("quilt-loader", Loader::Quilt), ("forge", Loader::Forge), ("neoforge", Loader::NeoForge)];

fn read_modrinth(index: &Value) -> Result<Pack> {
    let needs = &index["dependencies"];
    let mut pack = Pack {
        name: index["name"].as_str().unwrap_or("Modpack").into(),
        minecraft: needs["minecraft"].as_str().ok_or("O modpack não diz a versão do Minecraft.")?.into(),
        overrides: vec!["overrides/".into(), "client-overrides/".into()],
        ..Default::default()
    };
    for (name, loader) in NEEDS {
        if let Some(edition) = needs[name].as_str() {
            (pack.loader, pack.edition) = (loader, Some(edition.into()));
        }
    }
    if let Some(edition) = needs[RUST.0].as_str() {
        if pack.loader != Loader::Vanilla {
            return Err("O modpack pede o Minecraft em Rust e um loader de Java ao mesmo tempo.".into());
        }
        if edition != RUST.1 {
            return Err("Este modpack precisa de um LuxLauncher mais novo.".into());
        }
        if !rust_game::supports(&pack.minecraft) {
            return Err(format!("O Minecraft {} ainda não existe em Rust.", pack.minecraft).into());
        }
        pack.loader = Loader::Rust;
    }
    for file in index["files"].as_array().into_iter().flatten().filter(|x| x["env"]["client"] != "unsupported") {
        let url = file["downloads"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|x| is_allowed(x)).ok_or("O modpack aponta para um endereço de download não permitido.")?;
        let hash = catalog::hash_of(&file["hashes"]);
        if hash == Hash::Unknown {
            return Err("O modpack não diz como conferir um dos arquivos.".into());
        }
        pack.files.push(PackFile { path: file["path"].as_str().unwrap_or_default().into(), url: url.into(), hash, size: file["fileSize"].as_u64().unwrap_or(0) });
    }
    Ok(pack)
}

fn is_allowed(url: &str) -> bool {
    url.strip_prefix("https://").and_then(|x| x.split('/').next()).is_some_and(|x| HOSTS.contains(&x))
}

fn read_curseforge(manifest: &Value, job: &Job) -> Result<Pack> {
    let minecraft = &manifest["minecraft"];
    let id = minecraft["modLoaders"].as_array().into_iter().flatten().filter_map(|x| x["id"].as_str()).find(|x| !x.is_empty()).unwrap_or_default();
    let (loader, edition) = match id.split_once('-') {
        Some((name, edition)) => {
            let loader = Loader::ALL.into_iter().find(|x| x.runs_mods() && x.name().eq_ignore_ascii_case(name));
            (loader.ok_or_else(|| format!("O loader deste modpack não é suportado: {id}"))?, Some(edition.into()))
        }
        None => (Loader::Vanilla, None),
    };
    let wanted = manifest["files"].as_array().map_or(&[][..], |x| x);
    let mut files = Vec::new();
    for file in wanted {
        job.check()?;
        job.show(&format!("Lendo o modpack: {} de {}", files.len(), wanted.len()), files.len() as f64 / wanted.len() as f64);
        let found = catalog::curseforge_exact(&file["projectID"].to_string(), &file["fileID"].to_string())?;
        let folder = if found.name.to_lowercase().ends_with(".zip") { "resourcepacks" } else { "mods" };
        files.push(PackFile { path: format!("{folder}/{}", found.name.rsplit(['/', '\\']).next().unwrap_or_default()), url: found.url, hash: found.hash, size: 0 });
    }
    Ok(Pack {
        name: manifest["name"].as_str().unwrap_or("Modpack").into(),
        minecraft: minecraft["version"].as_str().ok_or("O modpack não diz a versão do Minecraft.")?.into(),
        loader,
        edition,
        files,
        overrides: vec![format!("{}/", manifest["overrides"].as_str().unwrap_or("overrides").trim_end_matches('/'))],
    })
}

fn extract(zip: &mut Zip, prefix: &str, folder: &Path) -> Result<()> {
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        let full = entry.name()?.into_owned();
        let Some(name) = full.get(..prefix.len()).filter(|x| x.eq_ignore_ascii_case(prefix)).map(|_| &full[prefix.len()..]) else { continue };
        if !entry.is_file() || name.is_empty() {
            continue;
        }
        let target = paths::inside(folder, name)?;
        paths::parent(&target)?;
        std::io::copy(&mut entry, &mut File::create(target)?)?;
    }
    Ok(())
}

// Saving

const PRIVATE: [&str; 9] = ["launcher-logs", "logs", "crash-reports", "screenshots", "usercache.json", "usernamecache.json", "debug", "downloads", installation::PICTURE];
const USUAL: [&str; 7] = ["mods", "config", "defaultconfigs", "resourcepacks", "shaderpacks", "kubejs", "scripts"];

/// One file or folder that can go in the pack.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    /// Starts chosen. Personal files are offered, but only when the player asks.
    pub usual: bool,
}

impl Part {
    pub fn text(&self) -> String {
        match self.name.as_str() {
            "mods" => "Mods",
            "config" => "Configurações dos mods (config)",
            "resourcepacks" => "Texturas",
            "shaderpacks" => "Shaders",
            "options.txt" => "Suas opções e teclas (options.txt)",
            "servers.dat" => "Sua lista de servidores (servers.dat)",
            "saves" => "Seus mundos (saves)",
            other => other,
        }
        .into()
    }
}

pub fn parts(item: &Installation) -> Vec<Part> {
    let mut found: Vec<Part> = paths::list(&item.folder())
        .into_iter()
        .filter(|x| x.is_file() || !paths::walk(x).is_empty())
        .map(|x| paths::name_of(&x))
        .filter(|x| !x.starts_with('.') && !PRIVATE.iter().any(|y| y.eq_ignore_ascii_case(x)))
        .map(|name| Part { usual: USUAL.contains(&name.as_str()), name })
        .collect();
    found.sort_by_key(|x| (USUAL.iter().position(|y| *y == x.name).unwrap_or(USUAL.len()), x.name.clone()));
    found
}

/// Saves the pack. Returns how many files it downloads from Modrinth, and how many are inside it.
pub fn save(item: &Installation, name: &str, version: &str, summary: &str, parts: &[String], target: &Path, job: &Job) -> Result<(usize, usize)> {
    if item.is_rust() || item.loader == Loader::OptiFine {
        return Err("Este tipo de instalação não pode virar um modpack do Modrinth.".into());
    }
    job.say("Procurando os arquivos no Modrinth...");
    let mut items: Vec<Content> = files::content(item).into_iter().filter(|x| x.enabled() && parts.iter().any(|y| y == files::folder_of(x.kind))).collect();
    content::describe(&mut items)?;
    let folder = item.folder();
    let mut linked: Vec<(String, Known)> = items.iter().filter_map(|x| Some((paths::relative(&folder, &x.path), x.known.clone()?))).collect();
    linked.sort_by(|a, b| a.0.cmp(&b.0));

    let mut inside: Vec<(PathBuf, String)> = Vec::new();
    for part in parts {
        let path = paths::inside(&folder, part)?;
        for file in if path.is_dir() { paths::walk(&path) } else { vec![path] } {
            let name = paths::relative(&folder, &file);
            let left_out = linked.iter().any(|x| x.0 == name) || name.to_lowercase().ends_with(OFF) || paths::name_of(&file) == "session.lock";
            if file.is_file() && !left_out {
                inside.push((file, format!("overrides/{name}")));
            }
        }
    }
    let index = serde_json::to_string_pretty(&index(item, name, version, summary, &linked)?)?;
    files::write_zip(target, &inside, Some(("modrinth.index.json", &index)), job, "Guardando o modpack")?;
    Ok((linked.len(), inside.len()))
}

fn index(item: &Installation, name: &str, version: &str, summary: &str, linked: &[(String, Known)]) -> Result<Value> {
    let mut needs = json!({"minecraft": item.minecraft});
    if let Some((key, _)) = NEEDS.iter().find(|x| x.1 == item.loader) {
        let edition = installation::edition(&item.profile, &item.minecraft).ok_or_else(|| format!("Não foi possível descobrir a versão do {} desta instalação.", item.loader.name()))?;
        needs[*key] = edition.into();
    } else if item.loader == Loader::Rust {
        needs[RUST.0] = RUST.1.into();
    }
    // The format only takes these three words, and what is in the pack must reach the player.
    let side = |x: &str| if x == "required" { "required" } else { "optional" };
    let files: Vec<Value> = linked
        .iter()
        .map(|(path, file)| {
            let server = if file.server == "unsupported" { "unsupported" } else { side(&file.server) };
            json!({"path": path, "hashes": {"sha1": file.sha1, "sha512": file.sha512}, "env": {"client": side(&file.client), "server": server}, "downloads": [file.url], "fileSize": file.size})
        })
        .collect();
    Ok(json!({"formatVersion": 1, "game": "minecraft", "versionId": version, "name": name, "summary": summary, "files": files, "dependencies": needs}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_is_read_back() {
        let item = Installation { profile: "fabric-loader-0.16.0-1.20.1".into(), minecraft: "1.20.1".into(), loader: Loader::Fabric, ..Default::default() };
        let mut file = content::example();
        file.url = "https://cdn.modrinth.com/a.jar".into();
        file.server = "unknown".into();
        let index = index(&item, "Meu", "1.0", "", &[("mods/a.jar".into(), file.clone())]).unwrap();
        assert_eq!(index["files"][0]["env"], json!({"client": "required", "server": "optional"}));
        let pack = read_modrinth(&index).unwrap();
        assert_eq!((pack.minecraft.as_str(), pack.loader, pack.edition.as_deref()), ("1.20.1", Loader::Fabric, Some("0.16.0")));
        assert_eq!(pack.files, [PackFile { path: "mods/a.jar".into(), url: file.url, hash: Hash::Sha512("aa".into()), size: 2 }]);
    }

    #[test]
    fn packs_for_the_versions_in_rust() {
        let pack = |minecraft: &str, edition: &str| read_modrinth(&json!({"dependencies": {"minecraft": minecraft, "luxlauncher-rust": edition}, "files": []}));
        assert_eq!(pack("26.4.1", "1").unwrap().loader, Loader::Rust);
        let item = Installation { profile: "1.20.1".into(), minecraft: "1.20.1".into(), loader: Loader::Rust, ..Default::default() };
        assert_eq!(read_modrinth(&index(&item, "Meu", "1.0", "", &[]).unwrap()).unwrap().loader, Loader::Rust);
        assert!(pack("26.4.1", "2").is_err() && pack("1.8.9", "1").is_err());
        assert!(read_modrinth(&json!({"dependencies": {"minecraft": "26.4.1", "luxlauncher-rust": "1", "fabric-loader": "0.16.0"}})).is_err());
    }

    #[test]
    fn packs_only_download_from_known_servers() {
        let pack = |url: &str| json!({"dependencies": {"minecraft": "1.20.1"}, "files": [{"path": "mods/a.jar", "downloads": [url], "hashes": {"sha1": "a"}}]});
        assert!(read_modrinth(&pack("https://cdn.modrinth.com/a.jar")).is_ok());
        for url in ["http://cdn.modrinth.com/a.jar", "https://cdn.modrinth.com.evil.net/a.jar", "https://evil.net/cdn.modrinth.com", "https://a@evil.net/"] {
            assert!(read_modrinth(&pack(url)).is_err(), "{url}");
        }
        let forge = read_curseforge(&json!({"name": "A", "minecraft": {"version": "1.20.1", "modLoaders": [{"id": "forge-47.4.0"}]}, "files": [], "overrides": "o"}), &Job::quiet()).unwrap();
        assert_eq!((forge.loader, forge.edition.as_deref(), forge.overrides), (Loader::Forge, Some("47.4.0"), vec!["o/".into()]));
        assert!(read_curseforge(&json!({"minecraft": {"version": "1", "modLoaders": [{"id": "rust-1"}]}}), &Job::quiet()).is_err());
    }
}
