//! Installs and opens LuxLauncher's Minecraft in Rust, made from Horizon (rust/README.md), through Horizon's Launch API:
//! https://github.com/horizon-rust/horizon/blob/main/docs/api/launch-guide.md
//!
//! One game plays every version: its worlds are always of `NEWEST`, and the version chosen says how it talks to servers.
//! It is only for an account that owns Java Edition, because the resources come from the player's own Minecraft.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zip::ZipArchive;

use super::account::{self, Session};
use super::game::{self, GameRun};
use super::http::{self, Hash};
use super::installation::{Installation, Loader};
use super::job::{Job, Result};
use super::settings::Settings;
use super::{REPOSITORY, paths};

pub const NEWEST: &str = "26.4.1";
/// The installation that is always in the list. The player adds the other versions in Nova instalação.
pub const MAIN: &str = "rust-26.4.1";
const CLIENT: &str = "horizon-client.exe";
const PREPARER: &str = "horizon-prepare.exe";
const ASSET: &str = "luxlauncher-rust-windows-x64.zip";
/// The build this launcher opens, published by .github/workflows/rust-game.yml.
const BUILD: &str = "1";
const SHA256: &str = "a50aedf8989183fc920af4c09e5f47937f88f76ad103a04cb7fad2941a499129";

/// Protocol number of each version's servers.
const PROTOCOLS: &[(&str, u16)] = &[
    ("26.4.1", 779),
    ("26.4", 778),
    ("26.3", 777),
    ("26.2", 776),
    ("26.1.2", 775),
    ("26.1.1", 775),
    ("26.1", 775),
    ("1.21.11", 774),
    ("1.21.10", 773),
    ("1.21.9", 773),
    ("1.21.8", 772),
    ("1.21.7", 772),
    ("1.21.6", 771),
    ("1.21.5", 770),
    ("1.21.4", 769),
    ("1.21.3", 768),
    ("1.21.2", 768),
    ("1.21.1", 767),
    ("1.21", 767),
    ("1.20.6", 766),
    ("1.20.5", 766),
    ("1.20.4", 765),
    ("1.20.3", 765),
    ("1.20.2", 764),
    ("1.20.1", 763),
    ("1.20", 763),
    ("1.19.4", 762),
    ("1.19.3", 761),
    ("1.19.2", 760),
    ("1.19.1", 760),
    ("1.19", 759),
    ("1.18.2", 758),
    ("1.18.1", 757),
    ("1.18", 757),
    ("1.17.1", 756),
    ("1.17", 755),
    ("1.16.5", 754),
];

fn protocol(minecraft: &str) -> Option<u16> {
    PROTOCOLS.iter().find(|x| x.0 == minecraft).map(|x| x.1)
}

pub fn supports(minecraft: &str) -> bool {
    protocol(minecraft).is_some()
}

pub fn main_installation() -> Installation {
    Installation { id: MAIN.into(), name: format!("Minecraft {NEWEST} em Rust"), profile: NEWEST.into(), minecraft: NEWEST.into(), loader: Loader::Rust, ..Default::default() }
}

fn root() -> PathBuf {
    paths::root().join("Rust")
}
fn resources() -> PathBuf {
    root().join("resources")
}
/// Where the launcher kept Horizon's own builds until 2.2.0.
fn old() -> PathBuf {
    paths::root().join("Horizon")
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase")]
struct Installed {
    /// Folder of the unpacked game, inside Rust.
    folder: String,
    sha256: String,
    /// Account that was seen to own the game, so it can still play without internet.
    owner: String,
}

fn installed() -> Option<Installed> {
    let build: Installed = serde_json::from_slice(&fs::read(root().join("build.json")).ok()?).ok()?;
    paths::inside(&root(), &build.folder).is_ok_and(|x| x.join(CLIENT).is_file()).then_some(build)
}

fn program() -> Option<PathBuf> {
    installed().map(|x| root().join(x.folder))
}

pub fn is_installed() -> bool {
    installed().is_some()
}

/// False when this launcher brings a newer game than the installed one.
pub fn is_current() -> bool {
    installed().is_some_and(|x| x.sha256 == SHA256)
}

/// Horizon's rule for every launcher: the account that plays must own Minecraft: Java Edition.
pub fn require_owner(session: &Session) -> Result<()> {
    match account::shop(session) {
        Ok(shop) if account::owns(&shop) => Ok(()),
        Ok(_) => Err("Esta conta Microsoft não tem o Minecraft: Java Edition, que as versões em Rust exigem.".into()),
        // Without internet, an account that passed before keeps playing.
        Err(error) if error.is_offline() && installed().is_some_and(|x| x.owner == session.id) => Ok(()),
        Err(error) => Err(error),
    }
}

/// Downloads the game and prepares it with the player's Minecraft. The previous one stays until the new one is ready.
pub fn install(owner: &str, job: &Job) -> Result<()> {
    let staging = paths::Staging::new()?;
    let name = &SHA256[..12];
    let folder = root().join(name);
    let result = (|| {
        if !is_current() {
            let (zip, unpacked) = (staging.join(ASSET), staging.join("build"));
            http::fetch(&format!("{REPOSITORY}/releases/download/rust-{BUILD}/{ASSET}"), &zip, &Hash::Sha256(SHA256.into()), job, "Baixando o Minecraft em Rust")?;
            job.say("Abrindo o pacote do jogo...");
            unpack(&zip, &unpacked, job)?;
            paths::delete_quietly(&folder);
            paths::move_folder(&unpacked, &folder)?;
        }
        // What Horizon's own 26.4.1 prepared serves this game too, and saves the player some minutes.
        let before = old().join(NEWEST).join("resources");
        if !resources().exists() && before.is_dir() {
            let _ = fs::rename(before, resources());
        }
        if check(&folder, job)? != 0 {
            prepare(&folder, &staging, job)?;
        }
        Ok(())
    })();
    if let Err(error) = result {
        if installed().is_none_or(|x| x.folder != name) {
            paths::delete_quietly(&folder);
        }
        return Err(error);
    }
    paths::delete_quietly(&folder.join(".local")); // The preparer's copies of files the launcher already has.
    paths::write_atomically(&root().join("build.json"), serde_json::to_vec(&Installed { folder: name.into(), sha256: SHA256.into(), owner: owner.into() })?)?;
    for other in paths::list(&root()).into_iter().filter(|x| x.is_dir() && *x != folder && *x != resources()) {
        paths::delete_quietly(&other);
    }
    paths::delete_quietly(&old());
    Ok(())
}

fn unpack(zip: &Path, folder: &Path, job: &Job) -> Result<()> {
    let mut zip = ZipArchive::new(BufReader::new(File::open(zip)?))?;
    let prefix = zip.file_names().flatten().find_map(|x| x.strip_suffix(CLIENT).map(String::from)).ok_or("O pacote não contém o jogo.")?;
    for index in 0..zip.len() {
        job.check()?;
        let mut entry = zip.by_index(index)?;
        let Some(name) = entry.name()?.strip_prefix(prefix.as_str()).filter(|x| !x.is_empty()).map(String::from) else { continue };
        if entry.is_file() {
            let target = paths::inside(folder, &name)?;
            paths::parent(&target)?;
            std::io::copy(&mut entry, &mut File::create(target)?)?;
        }
    }
    Ok(())
}

/// Whether the installed game has everything it needs to open.
pub fn is_ready(job: &Job) -> Result<bool> {
    match program() {
        Some(folder) => Ok(check(&folder, job)? == 0),
        None => Ok(false),
    }
}

fn check(folder: &Path, job: &Job) -> Result<i32> {
    let mut command = preparer(folder);
    command.arg("--check").arg("--output").arg(resources());
    Ok(game::run(command, job, |_| {})?.0)
}

fn preparer(folder: &Path) -> Command {
    let mut command = Command::new(folder.join(PREPARER));
    command.current_dir(folder);
    command
}

/// Turns the player's own Minecraft files into what the Rust game reads. Java is only used here.
fn prepare(folder: &Path, staging: &Path, job: &Job) -> Result<()> {
    let java = game::java(&game::install(NEWEST, job)?)?;
    let java = java.parent().and_then(Path::parent).ok_or("O Java desta versão não foi encontrado.")?;
    let version: Value = serde_json::from_slice(&fs::read(paths::version_file(NEWEST, "json"))?)?;
    let server = &version["downloads"]["server"];
    let url = server["url"].as_str().ok_or("A Mojang não publicou o servidor desta versão, que a preparação usa.")?;
    let jar = staging.join("server.jar");
    http::fetch(url, &jar, &Hash::sha1(&server["sha1"]), job, "Baixando os dados do Minecraft")?;

    // Mojang republishes this file with other libraries, sounds or languages, and the preparer only takes the one its package names.
    let known = known_version(&serde_json::from_slice(&fs::read(folder.join("research-lock.json"))?)?)?;
    let described = staging.join(format!("{NEWEST}.json"));
    http::download(&format!("https://piston-meta.mojang.com/v1/packages/{known}/{NEWEST}.json"), &described, &Hash::Sha1(known), job, &|_, _| {})?;
    let missing: Vec<http::Item> = libraries(&serde_json::from_slice(&fs::read(&described)?)?)?.into_iter().filter(|x| !x.target.is_file()).collect();
    http::download_all(&missing, job, "Baixando Minecraft")?;

    let text = "Preparando o jogo em Rust...";
    job.say(text);
    let error = Mutex::new(String::new());
    let mut command = preparer(folder);
    command.arg("--prepare").arg("--server-jar").arg(&jar).arg("--version-json").arg(&described).arg("--minecraft-dir").arg(paths::minecraft());
    command.arg("--java-home").arg(java).arg("--output").arg(resources()).args(["--complete", "--progress", "json"]);
    let (code, _) = game::run(command, job, |line| {
        let Ok(said) = serde_json::from_str::<Value>(line) else { return };
        if let Some(part) = said["fraction"].as_f64() {
            job.show(text, part);
        }
        if let Some(said) = said["error"].as_str() {
            *super::lock(&error) = said.into();
        }
    })?;
    if code != 0 {
        return Err(format!("A preparação do jogo em Rust falhou. {}", super::lock(&error)).into());
    }
    Ok(())
}

/// SHA-1 of the version file that the package was made for.
fn known_version(research_lock: &Value) -> Result<String> {
    let sha1 = research_lock["minecraft"]["manifest_sha1"].as_str().filter(|x| x.len() == 40 && x.bytes().all(|x| x.is_ascii_hexdigit()));
    Ok(sha1.ok_or("O pacote do jogo em Rust está incompleto.")?.into())
}

/// The libraries that a version file asks for on Windows.
fn libraries(version: &Value) -> Result<Vec<http::Item>> {
    let wanted = |x: &&Value| {
        x["rules"].as_array().is_none_or(|rules| {
            rules.iter().rfind(|rule| rule["os"]["name"].as_str().is_none_or(|x| x == "windows")).is_some_and(|rule| rule["action"] == "allow")
        })
    };
    let files = version["libraries"].as_array().into_iter().flatten().filter(wanted).map(|x| &x["downloads"]["artifact"]).filter(|x| x.is_object());
    files
        .map(|x| {
            Ok(http::Item {
                url: x["url"].as_str().unwrap_or_default().into(),
                target: paths::inside(&paths::libraries(), x["path"].as_str().unwrap_or_default())?,
                hash: Hash::sha1(&x["sha1"]),
                size: x["size"].as_u64().unwrap_or(0),
            })
        })
        .collect()
}

/// Opens the game with the player's account, handed over by standard input so no other program can read it.
/// Without a session, which only the tests do, it opens single-player.
pub fn start(item: &Installation, session: Option<&Session>, settings: &Settings) -> Result<GameRun> {
    let folder = program().ok_or("O jogo em Rust não está instalado.")?;
    fs::create_dir_all(item.folder())?;
    let mut command = Command::new(folder.join(CLIENT));
    command.current_dir(item.folder()).args(arguments(item, session.is_some(), settings));
    for (name, value) in variables(&item.minecraft) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
    GameRun::start(command, &item.folder().join("launcher-logs"), session.map(said))
}

fn arguments(item: &Installation, online: bool, settings: &Settings) -> Vec<String> {
    let folder = item.folder().to_string_lossy().into_owned();
    let mut all = vec!["--resources".into(), resources().to_string_lossy().into_owned(), "--game-dir".into(), folder.clone(), "--home".into(), folder];
    all.extend(["--width".into(), settings.screen_width.to_string(), "--height".into(), settings.screen_height.to_string()]);
    if settings.full_screen {
        all.push("--fullscreen".into());
    }
    all.push(if online { "--session-stdin" } else { "--developer-single-player" }.into());
    all
}

/// How the game talks to servers. The newest version asks each server which one it is; the others are what the player chose.
fn variables(minecraft: &str) -> [(&'static str, Option<String>); 2] {
    let chosen = protocol(minecraft).filter(|_| minecraft != NEWEST);
    [("HORIZON_SERVER_PROTOCOL", chosen.map(|x| x.to_string())), ("LUX_VERSION", chosen.map(|_| minecraft.into()))]
}

fn said(session: &Session) -> String {
    let mut said = json!({"name": session.name, "uuid": session.id, "access_token": session.token, "user_type": "msa"});
    if !session.xuid.is_empty() {
        said["xuid"] = session.xuid.as_str().into();
    }
    said.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_version_says_how_to_talk_to_servers() {
        assert!(supports("26.4.1") && supports("1.16.5") && !supports("1.16.4") && !supports("1.8.9"));
        assert_eq!(variables("1.16.5"), [("HORIZON_SERVER_PROTOCOL", Some("754".into())), ("LUX_VERSION", Some("1.16.5".into()))]);
        assert_eq!(variables(NEWEST), [("HORIZON_SERVER_PROTOCOL", None), ("LUX_VERSION", None)]);
        assert_eq!(MAIN, format!("rust-{NEWEST}"));
    }

    #[test]
    fn the_account_goes_by_standard_input() {
        let session = Session { name: "Lua".into(), id: "a".into(), token: "secret".into(), xuid: String::new() };
        assert_eq!(said(&session), r#"{"name":"Lua","uuid":"a","access_token":"secret","user_type":"msa"}"#);
        let item = Installation { id: "x".into(), ..main_installation() };
        let all = arguments(&item, true, &Settings { full_screen: true, ..Default::default() });
        assert!(all.contains(&"--session-stdin".into()) && all.contains(&"--fullscreen".into()) && !all.iter().any(|x| x.contains("secret")));
        assert!(arguments(&item, false, &Settings::default()).contains(&"--developer-single-player".into()));
    }

    #[test]
    fn prepares_with_the_version_the_package_names() {
        let sha1 = "2e78ccd27d8b41f8450ba452a9d47689ee544578";
        assert_eq!(known_version(&json!({"minecraft": {"manifest_sha1": sha1}})).unwrap(), sha1);
        assert!(known_version(&json!({"minecraft": {"manifest_sha1": "../x"}})).is_err() && known_version(&json!({})).is_err());
        let library = |path: &str, rules: Value| json!({"rules": rules, "downloads": {"artifact": {"path": path, "url": "https://x/", "sha1": "a"}}});
        let found = libraries(&json!({"libraries": [
            library("a.jar", Value::Null),
            library("b.jar", json!([{"action": "allow", "os": {"name": "windows"}}])),
            library("c.jar", json!([{"action": "allow", "os": {"name": "osx"}}])),
            library("d.jar", json!([{"action": "allow"}, {"action": "disallow", "os": {"name": "osx"}}])),
            {"name": "none"}
        ]}))
        .unwrap();
        assert_eq!(found.iter().map(|x| paths::name_of(&x.target)).collect::<Vec<_>>(), ["a.jar", "b.jar", "d.jar"]);
    }
}
