//! Mods, modpacks, textures, shaders and worlds, from Modrinth and CurseForge.

use std::collections::{HashSet, VecDeque};
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde_json::{Value, json};
use zip::ZipArchive;

use super::files::folder_of;
use super::http::{self, Hash};
use super::installation::{Installation, Loader};
use super::job::{Error, Job, Kind as Problem, Result};
use super::paths;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum Kind {
    Mod,
    #[default]
    Modpack,
    ResourcePack,
    Shader,
    World,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Sort {
    #[default]
    Relevance,
    Downloads,
    Updated,
    Newest,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Source {
    #[default]
    Modrinth,
    CurseForge,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub author: String,
    pub summary: String,
    pub icon: Option<String>,
    pub downloads: f64,
    pub kind: Kind,
    pub page: String,
}

impl Project {
    pub fn downloads_text(&self) -> String {
        let short = |x: f64| format!("{:.1}", x).trim_end_matches(".0").replace('.', ",");
        match self.downloads {
            x if x >= 1e6 => format!("{} mi de downloads", short(x / 1e6)),
            x if x >= 1e3 => format!("{} mil downloads", short(x / 1e3)),
            x => format!("{x:.0} downloads"),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FileOf {
    pub name: String,
    pub url: String,
    pub hash: Hash,
    /// Projects this file needs to run.
    pub requires: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    pub source: Source,
    pub text: String,
    pub kind: Kind,
    pub minecraft: Option<String>,
    pub loader: Option<Loader>,
    pub sort: Sort,
    pub skip: usize,
}

pub const PAGE: usize = 40;
pub const MODRINTH: &str = "https://api.modrinth.com/v2";

/// CurseForge is only offered when the player has a key for it in CURSEFORGE_API_KEY.
pub fn curseforge_key() -> Option<&'static str> {
    static KEY: OnceLock<Option<String>> = OnceLock::new();
    KEY.get_or_init(|| std::env::var("CURSEFORGE_API_KEY").ok().map(|x| x.trim().to_string()).filter(|x| !x.is_empty())).as_deref()
}

/// Quilt also runs Fabric mods.
pub fn loader_ids(loader: Loader) -> Vec<String> {
    let name = loader.name().to_lowercase();
    if loader == Loader::Quilt { vec![name, "fabric".into()] } else { vec![name] }
}

fn modrinth_type(kind: Kind) -> Result<&'static str> {
    Ok(match kind {
        Kind::Mod => "mod",
        Kind::Modpack => "modpack",
        Kind::ResourcePack => "resourcepack",
        Kind::Shader => "shader",
        Kind::World => return Err("O Modrinth não tem mundos.".into()),
    })
}

pub fn search(search: &Search) -> Result<Vec<Project>> {
    match search.source {
        Source::Modrinth => search_modrinth(search),
        Source::CurseForge => search_curseforge(search),
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().into()
}

fn search_modrinth(search: &Search) -> Result<Vec<Project>> {
    let kind = modrinth_type(search.kind)?;
    let mut facets = vec![vec![format!("project_type:{kind}")]];
    if let Some(minecraft) = &search.minecraft {
        facets.push(vec![format!("versions:{minecraft}")]);
    }
    if let (Kind::Mod, Some(loader)) = (search.kind, search.loader) {
        facets.push(loader_ids(loader).iter().map(|x| format!("categories:{x}")).collect());
    }
    let words = search.text.trim();
    let order = match search.sort {
        Sort::Relevance if words.is_empty() => "downloads",
        Sort::Relevance => "relevance",
        Sort::Downloads => "downloads",
        Sort::Updated => "updated",
        Sort::Newest => "newest",
    };
    let facets = json!(facets).to_string();
    let answer = http::json(&format!("{MODRINTH}/search?{}", http::form(&[("limit", &PAGE.to_string()), ("offset", &search.skip.to_string()), ("index", order), ("query", words), ("facets", &facets)])))?;
    Ok(answer["hits"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| Project {
            id: text(&x["project_id"]),
            name: text(&x["title"]),
            author: text(&x["author"]),
            summary: text(&x["description"]),
            icon: x["icon_url"].as_str().filter(|x| !x.is_empty()).map(Into::into),
            downloads: x["downloads"].as_f64().unwrap_or(0.0),
            kind: search.kind,
            page: format!("https://modrinth.com/{kind}/{}", text(&x["slug"])),
        })
        .collect())
}

fn curseforge(path: &str) -> Result<Value> {
    let key = curseforge_key().ok_or("Modpacks do CurseForge precisam de uma chave em CURSEFORGE_API_KEY. Os do Modrinth (.mrpack) funcionam sem chave.")?;
    let request = http::request("GET", &format!("https://api.curseforge.com/v1/{path}")).header("x-api-key", key);
    match http::answer(http::build(request, Vec::new())?)? {
        (401 | 403, _) => Err("O CurseForge recusou a chave configurada em CURSEFORGE_API_KEY.".into()),
        answer => http::success(answer),
    }
}

fn curseforge_filters(kind: Kind, minecraft: Option<&str>, loader: Option<Loader>) -> String {
    let mut filters = minecraft.map(|x| format!("&gameVersion={}", http::escape(x))).unwrap_or_default();
    let number = match loader {
        Some(Loader::Forge) => 1,
        Some(Loader::Fabric) => 4,
        Some(Loader::Quilt) => 5,
        Some(Loader::NeoForge) => 6,
        _ => return filters,
    };
    if kind == Kind::Mod && minecraft.is_some() {
        filters.push_str(&format!("&modLoaderType={number}"));
    }
    filters
}

fn search_curseforge(search: &Search) -> Result<Vec<Project>> {
    let class = match search.kind {
        Kind::Mod => 6,
        Kind::Modpack => 4471,
        Kind::ResourcePack => 12,
        Kind::Shader => 6552,
        Kind::World => 17,
    };
    let field = match search.sort {
        Sort::Relevance => 2,
        Sort::Downloads => 6,
        Sort::Updated => 3,
        Sort::Newest => 11,
    };
    let answer = curseforge(&format!(
        "mods/search?gameId=432&classId={class}&sortField={field}&sortOrder=desc&pageSize={PAGE}&index={}&searchFilter={}{}",
        search.skip,
        http::escape(search.text.trim()),
        curseforge_filters(search.kind, search.minecraft.as_deref(), search.loader)
    ))?;
    Ok(answer["data"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|x| Project {
            id: x["id"].to_string(),
            name: text(&x["name"]),
            author: text(&x["authors"][0]["name"]),
            summary: text(&x["summary"]),
            icon: x["logo"]["thumbnailUrl"].as_str().filter(|x| !x.is_empty()).map(Into::into),
            downloads: x["downloadCount"].as_f64().unwrap_or(0.0),
            kind: search.kind,
            page: x["links"]["websiteUrl"].as_str().unwrap_or("https://www.curseforge.com/minecraft").into(),
        })
        .collect())
}

/// The best file of a project for a game version and loader.
pub fn file_of(source: Source, id: &str, kind: Kind, minecraft: Option<&str>, loader: Option<Loader>) -> Result<FileOf> {
    match source {
        Source::Modrinth => modrinth_file(id, kind, minecraft, loader),
        Source::CurseForge => {
            let answer = curseforge(&format!("mods/{}/files?pageSize=50{}", http::escape(id), curseforge_filters(kind, minecraft, loader)))?;
            let files = answer["data"].as_array().into_iter().flatten();
            let newest = files.max_by_key(|x| text(&x["fileDate"])).ok_or("Nenhum arquivo compatível foi encontrado para esta versão.")?;
            curseforge_file(id, newest)
        }
    }
}

fn modrinth_file(id: &str, kind: Kind, minecraft: Option<&str>, loader: Option<Loader>) -> Result<FileOf> {
    let mut filters = Vec::new();
    let version = minecraft.map(|x| json!([x]).to_string());
    if let Some(version) = &version {
        filters.push(("game_versions", version.as_str()));
    }
    let loaders = loader.filter(|_| kind == Kind::Mod).map(|x| json!(loader_ids(x)).to_string());
    if let Some(loaders) = &loaders {
        filters.push(("loaders", loaders.as_str()));
    }
    let answer = http::json(&format!("{MODRINTH}/project/{}/version?{}", http::escape(id), http::form(&filters)))?;
    let missing = || {
        let loader = loader.map(|x| format!(" com {}", x.name())).unwrap_or_default();
        Error::from(format!("\"{id}\" não tem um arquivo para Minecraft {}{loader}.", minecraft.unwrap_or_default()))
    };
    let versions = answer.as_array().filter(|x| !x.is_empty()).ok_or_else(missing)?;
    // The API answers newest first; a finished release is better than a newer beta.
    let version = versions.iter().find(|x| x["version_type"] == "release").unwrap_or(&versions[0]);
    let files = version["files"].as_array().filter(|x| !x.is_empty()).ok_or_else(missing)?;
    let file = files.iter().find(|x| x["primary"] == true).unwrap_or(&files[0]);
    let requires = if kind == Kind::Mod { version["dependencies"].as_array().into_iter().flatten().filter(|x| x["dependency_type"] == "required").filter_map(|x| x["project_id"].as_str().map(Into::into)).collect() } else { Vec::new() };
    Ok(FileOf { name: text(&file["filename"]), url: text(&file["url"]), hash: hash_of(&file["hashes"]), requires })
}

/// The strongest hash Modrinth gives for a file.
pub fn hash_of(hashes: &Value) -> Hash {
    match hashes["sha512"].as_str() {
        Some(sha512) => Hash::Sha512(sha512.into()),
        None => Hash::sha1(&hashes["sha1"]),
    }
}

pub fn curseforge_exact(project: &str, file: &str) -> Result<FileOf> {
    curseforge_file(project, &curseforge(&format!("mods/{project}/files/{file}"))?["data"])
}

fn curseforge_file(project: &str, file: &Value) -> Result<FileOf> {
    let id = file["id"].to_string();
    let url = match file["downloadUrl"].as_str().filter(|x| !x.is_empty()) {
        Some(url) => url.to_string(),
        None => curseforge(&format!("mods/{project}/files/{id}/download-url")).map(|x| text(&x["data"])).or_else(|x| if x.kind == Problem::Status(404) { Ok(String::new()) } else { Err(x) })?,
    };
    if url.is_empty() {
        return Err("O autor deste projeto não permite downloads fora do CurseForge.".into());
    }
    let sha1 = file["hashes"].as_array().into_iter().flatten().find(|x| x["algo"] == 1).map_or(Hash::Unknown, |x| Hash::sha1(&x["value"]));
    let requires = file["dependencies"].as_array().into_iter().flatten().filter(|x| x["relationType"] == 3).map(|x| x["modId"].to_string()).collect();
    Ok(FileOf { name: file["fileName"].as_str().map_or(format!("{id}.jar"), Into::into), url, hash: sha1, requires })
}

/// Where a file goes in a folder. Only its name counts, never a path.
pub fn target_in(folder: &Path, name: &str) -> Result<PathBuf> {
    paths::inside(folder, name.rsplit(['/', '\\']).next().unwrap_or(name))
}

pub fn download(file: &FileOf, folder: &Path, job: &Job, text: &str) -> Result<PathBuf> {
    let target = target_in(folder, &file.name)?;
    if !target.is_file() {
        http::fetch(&file.url, &target, &file.hash, job, text)?;
    }
    Ok(target)
}

/// Puts the item in the installation, along with the mods it requires. Returns how many files were added.
pub fn install(source: Source, project: &Project, into: &Installation, job: &Job) -> Result<usize> {
    let folder = into.folder().join(folder_of(project.kind));
    fs::create_dir_all(&folder)?;
    if project.kind == Kind::World {
        let staging = paths::Staging::new()?;
        let world = file_of(source, &project.id, Kind::World, Some(&into.minecraft), None)?;
        extract_world(&download(&world, &staging, job, &format!("Baixando {}", project.name))?, &folder)?;
        return Ok(1);
    }
    let loader = (project.kind == Kind::Mod).then_some(into.loader);
    let mut pending = VecDeque::from([project.id.clone()]);
    let mut seen = HashSet::from([project.id.clone()]);
    let mut added = 0;
    while let Some(id) = pending.pop_front() {
        job.check()?;
        let file = file_of(source, &id, project.kind, Some(&into.minecraft), loader)?;
        if !target_in(&folder, &file.name)?.is_file() {
            added += 1;
        }
        download(&file, &folder, job, &format!("Baixando {}", file.name))?;
        pending.extend(file.requires.into_iter().filter(|x| seen.insert(x.clone())));
    }
    Ok(added)
}

fn extract_world(archive: &Path, saves: &Path) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(archive)?))?;
    // Some worlds are zipped without their own folder; level.dat at the root shows it.
    let folder = if zip.index_for_name("level.dat").is_none() { saves.to_path_buf() } else { saves.join(paths::stem_of(archive)) };
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index)?;
        if !entry.is_file() {
            continue;
        }
        let target = paths::inside(&folder, &entry.name()?)?;
        if target.exists() {
            return Err("Você já tem um mundo com este nome nesta instalação.".into());
        }
        paths::parent(&target)?;
        std::io::copy(&mut entry, &mut File::create(target)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_filters_read_well() {
        let project = |downloads| Project { id: String::new(), name: String::new(), author: String::new(), summary: String::new(), icon: None, downloads, kind: Kind::Mod, page: String::new() };
        assert_eq!([1.5e6, 2e6, 12_340.0, 7.0].map(|x| project(x).downloads_text()), ["1,5 mi de downloads", "2 mi de downloads", "12,3 mil downloads", "7 downloads"]);
        assert_eq!(loader_ids(Loader::Quilt), ["quilt", "fabric"]);
        assert_eq!(curseforge_filters(Kind::Mod, Some("1.20.1"), Some(Loader::Fabric)), "&gameVersion=1.20.1&modLoaderType=4");
        assert_eq!(curseforge_filters(Kind::Shader, Some("1.20.1"), Some(Loader::Fabric)), "&gameVersion=1.20.1");
        assert_eq!(target_in(Path::new("mods"), "../../a.jar").unwrap(), Path::new("mods").join("a.jar"));
        assert!(target_in(Path::new("mods"), "..").is_err());
    }
}
