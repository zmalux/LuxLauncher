//! Finds and installs Fabric, Quilt, Forge and NeoForge for a game version.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Read, Seek};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::Value;
use zip::ZipArchive;

use super::http::{self, Hash};
use super::installation::Loader;
use super::job::{Error, Job, Result};
use super::{game, lock, paths};

const FABRIC: &str = "https://meta.fabricmc.net/v2/versions";
const QUILT: &str = "https://meta.quiltmc.org/v3/versions";
const FORGE: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge/";
const NEOFORGE: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge/";

/// The loaders published for this version. One whose server doesn't answer is left out.
pub fn available(minecraft: &str) -> Vec<Loader> {
    const ASKED: [Loader; 4] = [Loader::Fabric, Loader::Forge, Loader::NeoForge, Loader::Quilt];
    std::thread::scope(|scope| {
        let answers = ASKED.map(|loader| {
            scope.spawn(move || {
                published(loader).is_ok_and(|versions| match loader {
                    Loader::Fabric | Loader::Quilt => versions.iter().any(|x| x == minecraft),
                    _ => newest(versions.iter(), &prefix(loader, minecraft)).is_some(),
                })
            })
        });
        ASKED.into_iter().zip(answers).filter_map(|(loader, answer)| answer.join().unwrap_or(false).then_some(loader)).collect()
    })
}

/// Game versions for Fabric and Quilt, and full editions for the other two.
fn published(loader: Loader) -> Result<Arc<Vec<String>>> {
    static KNOWN: Mutex<Option<HashMap<Loader, Arc<Vec<String>>>>> = Mutex::new(None);
    if let Some(found) = lock(&KNOWN).as_ref().and_then(|x| x.get(&loader)) {
        return Ok(found.clone());
    }
    let versions = match loader {
        Loader::Fabric => names(&http::json(&format!("{FABRIC}/game"))?),
        Loader::Quilt => names(&http::json(&format!("{QUILT}/game"))?),
        Loader::Forge => maven(&http::text(&format!("{FORGE}maven-metadata.xml"))?),
        _ => maven(&http::text(&format!("{NEOFORGE}maven-metadata.xml"))?),
    };
    let versions = Arc::new(versions);
    lock(&KNOWN).get_or_insert_default().insert(loader, versions.clone());
    Ok(versions)
}

fn names(list: &Value) -> Vec<String> {
    list.as_array().into_iter().flatten().filter_map(|x| x["version"].as_str().map(Into::into)).collect()
}

fn maven(page: &str) -> Vec<String> {
    page.split("<version>").skip(1).filter_map(|x| x.split_once("</version>")).map(|x| x.0.trim().into()).collect()
}

/// How the editions for a game version start.
fn prefix(loader: Loader, minecraft: &str) -> String {
    if loader == Loader::Forge {
        return format!("{minecraft}-");
    }
    let Some(rest) = minecraft.strip_prefix("1.") else {
        return if minecraft.matches('.').count() == 1 { format!("{minecraft}.0.") } else { format!("{minecraft}.") };
    };
    if rest.contains('.') { format!("{rest}.") } else { format!("{rest}.0.") }
}

/// Newest edition with this prefix, by number: the servers don't list them in order. Stable editions win.
fn newest<'a>(versions: impl Iterator<Item = &'a String>, prefix: &str) -> Option<&'a str> {
    let stable = |x: &str| !x.contains("alpha") && !x.contains("beta");
    let number = |x: &str| x[prefix.len()..].split('-').next().unwrap_or_default().to_string();
    versions.map(String::as_str).filter(|x| x.starts_with(prefix)).max_by(|a, b| stable(a).cmp(&stable(b)).then_with(|| compare(&number(a), &number(b))))
}

fn compare(a: &str, b: &str) -> Ordering {
    let numbers = |x: &str| x.split('.').map(|x| x.parse().unwrap_or(0)).collect::<Vec<u64>>();
    let (mut a, mut b) = (numbers(a), numbers(b));
    let length = a.len().max(b.len());
    a.resize(length, 0);
    b.resize(length, 0);
    a.cmp(&b)
}

fn unpublished(loader: Loader, minecraft: &str) -> Error {
    format!("{} ainda não tem uma edição para Minecraft {minecraft}.", loader.name()).into()
}

/// Installs the loader and returns the profile that starts it. Without an edition, the newest is used.
pub fn install(loader: Loader, minecraft: &str, edition: Option<&str>, job: &Job) -> Result<String> {
    job.say(&format!("Procurando {} para Minecraft {minecraft}...", loader.name()));
    if let Some((server, name)) = match loader {
        Loader::Fabric => Some((FABRIC, "fabric-loader")),
        Loader::Quilt => Some((QUILT, "quilt-loader")),
        _ => None,
    } {
        let edition = match edition {
            Some(edition) => edition.to_string(),
            None => {
                let list = http::json(&format!("{server}/loader/{}", http::escape(minecraft)))?;
                let editions: Vec<String> = list.as_array().into_iter().flatten().filter_map(|x| x["loader"]["version"].as_str().map(Into::into)).collect();
                newest(editions.iter(), "").ok_or_else(|| unpublished(loader, minecraft))?.into()
            }
        };
        let mut profile = http::json(&format!("{server}/loader/{}/{}/profile/json", http::escape(minecraft), http::escape(&edition)))?;
        let id = format!("{name}-{edition}-{minecraft}");
        profile["id"] = id.as_str().into();
        paths::write_atomically(&paths::inside(&paths::versions(), &format!("{id}/{id}.json"))?, serde_json::to_vec(&profile)?)?;
        return Ok(id);
    }

    let (root, name) = if loader == Loader::Forge { (FORGE, "forge") } else { (NEOFORGE, "neoforge") };
    let full = match edition {
        Some(edition) if loader == Loader::Forge => {
            // Forge for 1.7 to 1.9 repeats the game version at the end of its name.
            let wanted = format!("{minecraft}-{edition}");
            published(loader)?.iter().find(|x| **x == wanted || x.starts_with(&format!("{wanted}-"))).cloned().unwrap_or(wanted)
        }
        Some(edition) => edition.into(),
        None => newest(published(loader)?.iter(), &prefix(loader, minecraft)).ok_or_else(|| unpublished(loader, minecraft))?.into(),
    };
    // The installer patches the original game, so the game and its Java come first.
    let java = game::java(&game::install(minecraft, job)?)?;
    let staging = paths::Staging::new()?;
    let installer = staging.join("installer.jar");
    http::fetch(&format!("{root}{full}/{name}-{full}-installer.jar"), &installer, &Hash::Unknown, job, &format!("Baixando {} {full}", loader.name()))?;
    job.say(&format!("Instalando {} {full}. Isso pode levar alguns minutos...", loader.name()));
    run_installer(loader.name(), &installer, minecraft, &java, job)
}

fn run_installer(name: &str, installer: &Path, minecraft: &str, java: &Path, job: &Job) -> Result<String> {
    let id = {
        let mut zip = ZipArchive::new(BufReader::new(File::open(installer)?))?;
        let mut profile = read_json(&mut zip, "install_profile.json")?;
        // Installers for 1.12 and older have no command line, so their two files are placed here.
        if profile["versionInfo"].is_object() {
            let version = profile["versionInfo"].take();
            return place_old_forge(&mut zip, &profile, version, minecraft);
        }
        let file = profile["json"].as_str().unwrap_or("version.json").trim_start_matches('/').to_string();
        read_json(&mut zip, &file)?["id"].as_str().ok_or("O instalador não informou o perfil.")?.to_string()
    };
    let profiles = paths::minecraft().join("launcher_profiles.json");
    if !profiles.is_file() {
        paths::write_atomically(&profiles, r#"{"profiles":{},"settings":{},"version":3}"#)?;
    }
    let folder = paths::minecraft();
    let run = || game::run_java(java, &folder, &["-jar", &installer.to_string_lossy(), "--installClient", &folder.to_string_lossy()], job);
    let (mut code, mut output) = run()?;
    // Their servers drop a library now and then. The installer keeps what it has, so another run only takes the rest.
    for _ in 0..2 {
        if code == 0 {
            break;
        }
        job.say(&format!("A instalação do {name} parou. Tentando de novo..."));
        (code, output) = run()?;
    }
    if code != 0 {
        let tail: Vec<&str> = output.trim().lines().rev().take(6).collect();
        return Err(format!("{name} não concluiu a instalação.\n{}", tail.into_iter().rev().collect::<Vec<_>>().join("\n")).into());
    }
    if !paths::version_file(&id, "json").is_file() {
        return Err(format!("{name} terminou sem criar o perfil {id}.").into());
    }
    Ok(id)
}

fn read_json(zip: &mut ZipArchive<impl Read + Seek>, name: &str) -> Result<Value> {
    let mut entry = zip.by_name(name).map_err(|_| "O instalador baixado não é reconhecido.")?;
    let mut data = Vec::new();
    entry.read_to_end(&mut data)?;
    Ok(serde_json::from_slice(&data)?)
}

fn place_old_forge(zip: &mut ZipArchive<impl Read + Seek>, profile: &Value, mut version: Value, minecraft: &str) -> Result<String> {
    let broken = "O instalador do Forge está incompleto.";
    let id = version["id"].as_str().ok_or(broken)?.to_string();
    let library = profile["install"]["path"].as_str().and_then(|x| game::maven_path(x, None)).ok_or(broken)?;
    let library = paths::inside(&paths::libraries(), &library)?;
    paths::parent(&library)?;
    let mut universal = zip.by_name(profile["install"]["filePath"].as_str().ok_or(broken)?).map_err(|_| broken)?;
    std::io::copy(&mut universal, &mut File::create(&library)?)?;

    if version["inheritsFrom"].is_null() {
        version["inheritsFrom"] = minecraft.into();
    }
    for item in version["libraries"].as_array_mut().into_iter().flatten() {
        if item["url"].as_str().is_some_and(|x| x.contains("files.minecraftforge.net")) {
            item["url"] = "https://maven.minecraftforge.net/".into();
        }
        // The one above came inside the installer: no server has it by this name.
        if item["name"] == profile["install"]["path"] {
            let path = paths::relative(&paths::libraries(), &library);
            item["downloads"] = serde_json::json!({"artifact": {"path": path, "url": ""}});
        }
    }
    let target = paths::inside(&paths::versions(), &format!("{id}/{id}.json"))?;
    paths::write_atomically(&target, serde_json::to_vec(&version)?)?;
    Ok(id)
}

/// Whether two files have the same content.
pub fn same_file(a: &Path, b: &Path) -> Result<bool> {
    Ok(a.metadata()?.len() == b.metadata()?.len() && fs::read(a)? == fs::read(b)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editions_are_compared_by_number() {
        let list = |x: &[&str]| x.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(newest(list(&["1.20.1-47.4.0", "1.20.1-47.10.0", "1.20-46.0.1"]).iter(), "1.20.1-"), Some("1.20.1-47.10.0"));
        assert_eq!(newest(list(&["21.1.9", "21.1.200-beta", "21.1.10"]).iter(), "21.1."), Some("21.1.10"));
        assert_eq!(newest(list(&["26.4.1.5-beta"]).iter(), &prefix(Loader::NeoForge, "26.4.1")), Some("26.4.1.5-beta"));
        assert_eq!(newest(list(&[]).iter(), ""), None);
        assert_eq!((prefix(Loader::NeoForge, "1.21"), prefix(Loader::NeoForge, "1.21.1"), prefix(Loader::NeoForge, "26.4")), ("21.0.".into(), "21.1.".into(), "26.4.0.".into()));
        assert_eq!(maven("<versions><version>1</version>\n<version> 2 </version></versions>"), ["1", "2"]);
    }
}
