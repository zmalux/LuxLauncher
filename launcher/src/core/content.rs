//! Recognises by hash the files of an installation, and finds newer editions for the same game version and loader.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::SystemTime;

use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::catalog::{Kind, MODRINTH, hash_of, loader_ids, target_in};
use super::files::{Content, OFF};
use super::http::{self, Hash};
use super::installation::Installation;
use super::job::{Job, Result};
use super::{lock, paths};

/// One published file and the project it belongs to.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub project: String,
    id: String,
    pub version: String,
    release: bool,
    published: Option<OffsetDateTime>,
    name: String,
    pub url: String,
    pub sha1: String,
    pub sha512: String,
    pub size: u64,
    pub title: String,
    pub icon: Option<String>,
    pub client: String,
    pub server: String,
}

/// Hash of a file that has not changed since it was read.
fn sha1_of(path: &PathBuf) -> Result<String> {
    type Read = HashMap<PathBuf, (u64, Option<SystemTime>, String)>;
    static READ: Mutex<Option<Read>> = Mutex::new(None);
    let data = path.metadata()?;
    let (size, when) = (data.len(), data.modified().ok());
    if let Some((_, _, sha1)) = lock(&READ).as_ref().and_then(|x| x.get(path)).filter(|x| x.0 == size && x.1 == when) {
        return Ok(sha1.clone());
    }
    let sha1 = http::digest::<sha1::Sha1>(path)?;
    lock(&READ).get_or_insert_default().insert(path.clone(), (size, when, sha1.clone()));
    Ok(sha1)
}

/// Fills in name, picture and version. Files Modrinth doesn't have keep their file name.
pub fn describe(items: &mut [Content]) -> Result<()> {
    static KNOWN: Mutex<Option<HashMap<String, Option<Known>>>> = Mutex::new(None);
    let hashes: Vec<String> = items.iter().map(|x| sha1_of(&x.path)).collect::<Result<_>>()?;
    let mut missing: Vec<String> = {
        let known = lock(&KNOWN);
        hashes.iter().filter(|x| known.as_ref().is_none_or(|known| !known.contains_key(*x))).cloned().collect()
    };
    missing.sort();
    missing.dedup();
    if !missing.is_empty() {
        let answer = http::post_json(&format!("{MODRINTH}/version_files"), &json!({"hashes": missing, "algorithm": "sha1"}))?;
        let mut found: Vec<Known> = answer.as_object().into_iter().flatten().filter_map(|(sha1, version)| read(version, Some(sha1))).collect();
        describe_projects(&mut found)?;
        let mut known = lock(&KNOWN);
        let known = known.get_or_insert_default();
        for sha1 in missing {
            let file = found.iter().find(|x| x.sha1 == sha1).cloned();
            known.insert(sha1, file);
        }
    }
    let known = lock(&KNOWN);
    for (item, sha1) in items.iter_mut().zip(hashes) {
        item.known = known.as_ref().and_then(|x| x.get(&sha1)).cloned().flatten();
    }
    Ok(())
}

fn describe_projects(files: &mut [Known]) -> Result<()> {
    let mut ids: Vec<&str> = files.iter().map(|x| x.project.as_str()).collect();
    ids.sort();
    ids.dedup();
    let mut projects = HashMap::new();
    for some in ids.chunks(100) {
        let answer = http::json(&format!("{MODRINTH}/projects?{}", http::form(&[("ids", &json!(some).to_string())])))?;
        for project in answer.as_array().into_iter().flatten() {
            projects.insert(project["id"].as_str().unwrap_or_default().to_string(), project.clone());
        }
    }
    for file in files {
        let Some(project) = projects.get(&file.project) else { continue };
        let text = |name: &str, other: &str| project[name].as_str().filter(|x| !x.is_empty()).unwrap_or(other).to_string();
        file.title = text("title", &file.name);
        file.icon = project["icon_url"].as_str().filter(|x| !x.is_empty()).map(Into::into);
        (file.client, file.server) = (text("client_side", "required"), text("server_side", "required"));
    }
    Ok(())
}

pub fn find_updates(items: &mut [Content], into: &Installation) -> Result<()> {
    // A finished release is never replaced by a beta, so both kinds are asked for apart.
    for kind in [Kind::Mod, Kind::ResourcePack, Kind::Shader] {
        for release in [true, false] {
            let belongs = |x: &Content| x.kind == kind && x.known.as_ref().is_some_and(|x| x.release == release);
            let hashes: Vec<&str> = items.iter().filter(|x| belongs(x)).filter_map(|x| x.known.as_ref()).map(|x| x.sha1.as_str()).collect();
            if hashes.is_empty() {
                continue;
            }
            let loaders = match kind {
                Kind::Mod => loader_ids(into.loader),
                Kind::Shader => ["iris", "optifine", "canvas", "vanilla"].map(Into::into).into(),
                _ => vec!["minecraft".into()],
            };
            let mut ask = json!({"hashes": hashes, "algorithm": "sha1", "game_versions": [into.minecraft], "loaders": loaders});
            if release {
                ask["version_types"] = json!(["release"]);
            }
            let answer = http::post_json(&format!("{MODRINTH}/version_files/update"), &ask)?;
            for item in items.iter_mut().filter(|x| belongs(x)) {
                let Some(known) = &item.known else { continue };
                item.update = read(&answer[&known.sha1], None).filter(|x| x.id != known.id && x.published > known.published && (x.release || !known.release));
            }
        }
    }
    Ok(())
}

/// Downloads the newer file first, so a failed download leaves the old one in place.
pub fn update(item: &Content, job: &Job) -> Result<()> {
    let next = item.update.as_ref().ok_or("Este arquivo já está na versão mais nova.")?;
    let folder = item.path.parent().ok_or("O arquivo não está em uma pasta.")?;
    let mut target = target_in(folder, &next.name)?;
    if !item.enabled() {
        target = paths::with_suffix(&target, OFF);
    }
    http::fetch(&next.url, &target, &Hash::Sha512(next.sha512.clone()), job, &format!("Atualizando {}", item.title()))?;
    if !target.to_string_lossy().eq_ignore_ascii_case(&item.path.to_string_lossy()) {
        fs::remove_file(&item.path)?;
    }
    Ok(())
}

/// Reads a version. `sha1` says which of its files is wanted; without it, the main one.
fn read(version: &Value, sha1: Option<&str>) -> Option<Known> {
    let files = version["files"].as_array()?;
    let file = files.iter().find(|x| sha1.map_or(x["primary"] == true, |sha1| x["hashes"]["sha1"] == sha1)).or(files.first())?;
    let text = |x: &Value| x.as_str().map(String::from);
    let Hash::Sha512(sha512) = hash_of(&file["hashes"]) else { return None };
    let name = text(&file["filename"])?;
    Some(Known {
        project: text(&version["project_id"])?,
        id: text(&version["id"])?,
        version: text(&version["version_number"]).unwrap_or_default(),
        release: version["version_type"] == "release",
        published: version["date_published"].as_str().and_then(|x| OffsetDateTime::parse(x, &Rfc3339).ok()),
        url: text(&file["url"])?,
        sha1: text(&file["hashes"]["sha1"])?,
        sha512,
        size: file["size"].as_u64().unwrap_or(0),
        title: name.clone(),
        name,
        icon: None,
        client: "required".into(),
        server: "required".into(),
    })
}

#[cfg(test)]
pub fn example() -> Known {
    read(
        &json!({"project_id": "P", "id": "V", "version_number": "1.0", "version_type": "release", "date_published": "2026-01-02T03:04:05Z", "files": [
            {"filename": "other.jar", "url": "https://x/other.jar", "primary": false, "size": 1, "hashes": {"sha1": "b", "sha512": "bb"}},
            {"filename": "a.jar", "url": "https://x/a.jar", "primary": true, "size": 2, "hashes": {"sha1": "a", "sha512": "aa"}}]}),
        None,
    )
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_main_file_of_a_version() {
        let known = example();
        assert_eq!((known.name.as_str(), known.sha512.as_str(), known.size, known.release), ("a.jar", "aa", 2, true));
        assert!(known.published.is_some() && read(&Value::Null, None).is_none());
    }
}
