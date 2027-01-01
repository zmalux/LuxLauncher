//! Installs and opens LuxLauncher's Minecraft in Rust, made from Horizon (rust/README.md), through Horizon's Launch API:
//! https://github.com/horizon-rust/horizon/blob/main/docs/api/launch-guide.md
//!
//! One game plays every version in `VERSIONS`, each with a folder of its own resources: what `NEWEST`'s preparer makes of
//! the player's Minecraft, and for the older ones what lux-prepare makes of that and of the older Minecraft.
//! It is only for who owns Java Edition, because the resources come from the player's own Minecraft. A nickname plays
//! alone on a PC where the launcher keeps an account that owns it.

use std::fs::{self, File};
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zip::ZipArchive;

use super::account::{self, Session};
use super::game::{self, GameRun};
use super::http::{self, Hash};
use super::installation::{Installation, Loader};
use super::job::{Error, Job, Result};
use super::settings::Settings;
use super::{REPOSITORY, paths};

pub const NEWEST: &str = "26.4.1";
/// The number its worlds carry.
const NEWEST_DATA: i32 = 5141;
/// The installation that is always in the list. The player adds the other versions in Nova instalação.
pub const MAIN: &str = "rust-26.4.1";
const CLIENT: &str = "horizon-client.exe";
const PREPARER: &str = "horizon-prepare.exe";
const OLDER_PREPARER: &str = "lux-prepare.exe";
const ASSET: &str = "luxlauncher-rust-windows-x64.zip";
/// The build this launcher opens, published by .github/workflows/rust-game.yml.
const BUILD: &str = "14";
const SHA256: &str = "947948821704054dba970f07c91efc8c84febfe03ac5af79b9c6ff4cfa8feea0";

/// The last version of the first data files, which the ones before 1.13 are made with too.
const FLAT: &str = "1.13.2";
/// The versions that are ready in Rust, with the protocol number of their servers. `lux-prepare --list` has the older ones.
const VERSIONS: &[(&str, u16)] = &[
    (NEWEST, 779), ("26.4", 778), ("26.3", 777), ("26.2", 776), ("26.1.2", 775), ("26.1.1", 775), ("26.1", 775), ("1.21.11", 774), ("1.21.10", 773),
    ("1.21.9", 773), ("1.21.8", 772), ("1.21.7", 772), ("1.21.6", 771), ("1.21.5", 770), ("1.21.4", 769), ("1.21.3", 768), ("1.21.2", 768),
    ("1.21.1", 767), ("1.21", 767), ("1.20.6", 766), ("1.20.5", 766), ("1.20.4", 765), ("1.20.3", 765), ("1.20.2", 764), ("1.20.1", 763),
    ("1.20", 763), ("1.19.4", 762), ("1.19.3", 761), ("1.19.2", 760), ("1.19.1", 760), ("1.19", 759), ("1.18.2", 758), ("1.18.1", 757), ("1.18", 757),
    ("1.17.1", 756), ("1.17", 755), ("1.16.5", 754), ("1.16.4", 754), ("1.16.3", 753), ("1.16.2", 751), ("1.16.1", 736), ("1.16", 735),
    ("1.15.2", 578), ("1.15.1", 575), ("1.15", 573), ("1.14.4", 498), ("1.14.3", 490), ("1.14.2", 485), ("1.14.1", 480), ("1.14", 477),
    ("1.13.2", 404), ("1.13.1", 401), ("1.13", 393), ("1.12.2", 340), ("1.12.1", 338),
    ("1.12", 335),
];

fn protocol(minecraft: &str) -> Option<u16> {
    VERSIONS.iter().find(|x| x.0 == minecraft).map(|x| x.1)
}

/// Whether `minecraft` came before `other`.
fn before(minecraft: &str, other: &str) -> bool {
    let numbers = |version: &str| version.split('.').flat_map(str::parse::<u32>).collect::<Vec<_>>();
    numbers(minecraft) < numbers(other)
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
/// What the game reads to be that version.
fn resources(minecraft: &str) -> PathBuf {
    if minecraft == NEWEST { root().join("resources") } else { root().join("versions").join(minecraft) }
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

/// The saved account that owns the game, for a nickname to play on this PC.
pub fn owner() -> Result<String> {
    let mut accounts: Vec<String> = account::all().into_iter().map(|x| x.id).collect();
    let before = installed().map(|x| x.owner).unwrap_or_default();
    accounts.sort_by_key(|x| *x != before);
    let mut last = Error::from("Para jogar em Rust com um nick, entre uma vez, no menu da conta, com uma conta Microsoft que tenha o Minecraft: Java Edition. Depois é só escolher o nick de novo.");
    for id in accounts {
        match account::renew_one(&id).and_then(|x| require_owner(&x)) {
            Ok(()) => return Ok(id),
            // Without internet, an account that passed before is still the owner.
            Err(error) if error.is_offline() && id == before => return Ok(id),
            Err(error) => last = error,
        }
    }
    Err(last)
}

/// Downloads the game and prepares that version with the player's Minecraft. The previous game stays until the new one is ready.
pub fn install(minecraft: &str, owner: &str, job: &Job) -> Result<()> {
    let staging = paths::Staging::new()?;
    let name = &SHA256[..12];
    let folder = root().join(name);
    let result = (|| {
        if !is_current() {
            let (zip, unpacked) = (staging.join(ASSET), staging.join("build"));
            let zip = match given() {
                Some(given) => given,
                None => {
                    http::fetch(&format!("{REPOSITORY}/releases/download/rust-{BUILD}/{ASSET}"), &zip, &Hash::Sha256(SHA256.into()), job, "Baixando o Minecraft em Rust")?;
                    zip
                }
            };
            job.say("Abrindo o pacote do jogo...");
            unpack(&zip, &unpacked, job)?;
            paths::delete_quietly(&folder);
            paths::move_folder(&unpacked, &folder)?;
        }
        // What Horizon's own 26.4.1 prepared serves this game too, and saves the player some minutes.
        let before = old().join(NEWEST).join("resources");
        if !resources(NEWEST).exists() && before.is_dir() {
            let _ = fs::rename(before, resources(NEWEST));
        }
        if !check(&folder, NEWEST, job)? {
            prepare(&folder, &staging, job)?;
        }
        if minecraft != NEWEST && !check(&folder, minecraft, job)? {
            prepare_older(&folder, minecraft, job)?;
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
    for other in paths::list(&root()).into_iter().filter(|x| x.is_dir() && *x != folder && !["resources", "versions"].contains(&paths::name_of(x).as_str())) {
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

/// A built game to use in place of the published one, for the tests.
fn given() -> Option<PathBuf> {
    if cfg!(test) { std::env::var_os("LUX_RUST_GAME").map(PathBuf::from) } else { None }
}

/// Whether the installed game has everything it needs to open that version.
pub fn is_ready(minecraft: &str, job: &Job) -> Result<bool> {
    let Some(folder) = program() else { return Ok(false) };
    Ok(check(&folder, NEWEST, job)? && (minecraft == NEWEST || check(&folder, minecraft, job)?))
}

fn check(folder: &Path, minecraft: &str, job: &Job) -> Result<bool> {
    let command = if minecraft == NEWEST {
        let mut command = preparer(folder);
        command.arg("--check").arg("--output").arg(resources(NEWEST));
        command
    } else {
        // A game from before the older versions were ready has no preparer for them.
        if !folder.join(OLDER_PREPARER).is_file() {
            return Ok(false);
        }
        let mut command = older_preparer(folder, minecraft);
        command.arg("--check");
        command
    };
    Ok(game::run(command, job, |_| {})?.0 == 0)
}

fn older_preparer(folder: &Path, minecraft: &str) -> Command {
    let mut command = Command::new(folder.join(OLDER_PREPARER));
    command.current_dir(folder).args(["--version", minecraft]).arg("--base").arg(resources(NEWEST)).arg("--output").arg(resources(minecraft));
    command
}

/// Makes an older version's resources from the newest one's and from the player's own copy of that version.
fn prepare_older(folder: &Path, minecraft: &str, job: &Job) -> Result<()> {
    let profile = game::install(minecraft, job)?;
    // The versions before it kept their recipes and drops in the code: `lux-prepare` starts from its files.
    let data = if before(minecraft, FLAT) { Some(game::install(FLAT, job)?) } else { None };
    let text = format!("Preparando o Minecraft {minecraft} em Rust...");
    job.say(&text);
    paths::parent(&resources(minecraft))?;
    let mut command = older_preparer(folder, minecraft);
    command.arg("--client-jar").arg(profile.jar()).arg("--asset-index").arg(profile.asset_index()?).arg("--assets-dir").arg(paths::minecraft().join("assets"));
    if let Some(data) = data {
        command.arg("--data-jar").arg(data.jar()).arg("--data-index").arg(data.asset_index()?);
    }
    let error = Mutex::new(String::new());
    let (code, _) = game::run(command, job, |line| {
        if let Some(said) = line.strip_prefix("error: ") {
            *super::lock(&error) = said.into();
        }
    })?;
    if code != 0 {
        return Err(format!("A preparação do Minecraft {minecraft} em Rust falhou. {}", super::lock(&error)).into());
    }
    Ok(())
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
    command.arg("--java-home").arg(java).arg("--output").arg(resources(NEWEST)).args(["--complete", "--progress", "json"]);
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
/// Without a session it plays alone, by the nickname of the settings.
pub fn start(item: &Installation, session: Option<&Session>, settings: &Settings) -> Result<GameRun> {
    let folder = program().ok_or("O jogo em Rust não está instalado.")?;
    fs::create_dir_all(item.folder())?;
    keep_newer_worlds_apart(item)?;
    let mut command = Command::new(folder.join(CLIENT));
    command.current_dir(item.folder()).args(arguments(item, session.is_some(), settings));
    match server_protocol(&item.minecraft) {
        Some(number) => command.env("HORIZON_SERVER_PROTOCOL", number),
        None => command.env_remove("HORIZON_SERVER_PROTOCOL"),
    };
    if let Some(icon) = game::asset(&item.minecraft, &["icons/icon_48x48.png", "icons/icon_32x32.png"]) {
        command.env("LUX_WINDOW_ICON", icon);
    }
    GameRun::start(command, &item.folder().join("launcher-logs"), session.map(said))
}

/// Until rust-1 the older versions played worlds of `NEWEST`, which their own land and blocks don't fit.
/// Those worlds stay in the installation's folder, in one of their own. A world that says another version saved it stays.
fn keep_newer_worlds_apart(item: &Installation) -> Result<()> {
    let (saves, mark) = (item.folder().join("saves"), item.folder().join("lux-version.txt"));
    if item.minecraft == NEWEST || mark.exists() {
        return Ok(());
    }
    let apart = item.folder().join(format!("saves-{NEWEST}"));
    for world in fs::read_dir(&saves).into_iter().flatten().flatten().map(|x| x.path()) {
        if world.is_dir() && data_version(&world).is_none_or(|x| x == NEWEST_DATA) {
            fs::create_dir_all(&apart)?;
            fs::rename(&world, apart.join(world.file_name().unwrap_or_default()))?;
        }
    }
    fs::write(mark, &item.minecraft)?;
    Ok(())
}

/// The number of the version that saved a world, from its `level.dat`.
fn data_version(world: &Path) -> Option<i32> {
    let mut level = Vec::new();
    GzDecoder::new(File::open(world.join("level.dat")).ok()?).take(16 << 20).read_to_end(&mut level).ok()?;
    // An NBT number: its kind, the length of its name, the name and four bytes.
    let name = b"\x03\x00\x0bDataVersion";
    let at = level.windows(name.len()).position(|x| x == name)? + name.len();
    Some(i32::from_be_bytes(level.get(at..at + 4)?.try_into().ok()?))
}

fn arguments(item: &Installation, online: bool, settings: &Settings) -> Vec<String> {
    let folder = item.folder().to_string_lossy().into_owned();
    let mut all = vec!["--resources".into(), resources(&item.minecraft).to_string_lossy().into_owned(), "--game-dir".into(), folder.clone(), "--home".into(), folder];
    all.extend(["--width".into(), settings.screen_width.to_string(), "--height".into(), settings.screen_height.to_string()]);
    if settings.full_screen {
        all.push("--fullscreen".into());
    }
    if online {
        all.push("--session-stdin".into());
    } else {
        all.push("--developer-single-player".into());
        if account::is_valid_nickname(&settings.nickname) {
            all.extend(["--name".into(), settings.nickname.clone()]);
        }
    }
    all
}

/// How the game talks to servers: the newest version asks each one which it is, and the others speak their own protocol.
fn server_protocol(minecraft: &str) -> Option<String> {
    protocol(minecraft).filter(|_| minecraft != NEWEST).map(|x| x.to_string())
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
    use std::io::Write;

    use flate2::{Compression, write::GzEncoder};

    use super::*;

    #[test]
    fn the_chosen_version_says_how_to_talk_to_servers() {
        assert!(supports("26.4.1") && supports("1.19.1") && supports("1.16.5") && supports("1.12") && !supports("1.11.2") && !supports("1.8.9"));
        assert_eq!(server_protocol("1.16.5").as_deref(), Some("754"));
        assert_eq!(server_protocol(NEWEST), None);
        assert_eq!(MAIN, format!("rust-{NEWEST}"));
    }

    #[test]
    fn the_account_goes_by_standard_input() {
        let session = Session { name: "Lua".into(), id: "a".into(), token: "secret".into(), xuid: String::new() };
        assert_eq!(said(&session), r#"{"name":"Lua","uuid":"a","access_token":"secret","user_type":"msa"}"#);
        let item = Installation { id: "x".into(), ..main_installation() };
        let all = arguments(&item, true, &Settings { full_screen: true, ..Default::default() });
        assert!(all.contains(&"--session-stdin".into()) && all.contains(&"--fullscreen".into()) && !all.iter().any(|x| x.contains("secret")));
        let alone = arguments(&item, false, &Settings { nickname: "Lua".into(), ..Default::default() });
        assert!(alone.ends_with(&["--developer-single-player".into(), "--name".into(), "Lua".into()]));
    }

    #[test]
    fn each_version_reads_its_own_resources() {
        let of = |minecraft: &str| arguments(&Installation { id: "x".into(), minecraft: minecraft.into(), ..Default::default() }, true, &Settings::default())[1].clone();
        assert!(of(NEWEST).ends_with("resources") && of("1.16.5").ends_with("1.16.5"));
    }

    #[test]
    fn worlds_of_the_newest_version_leave_an_older_ones_list_once() {
        let item = Installation { id: "worlds-apart".into(), minecraft: "1.16.5".into(), loader: Loader::Rust, ..Default::default() };
        paths::delete_quietly(&item.folder());
        for (name, version) in [("Casa", NEWEST_DATA), ("Sítio", 5023)] {
            let world = item.folder().join("saves").join(name);
            fs::create_dir_all(&world).unwrap();
            let mut level = GzEncoder::new(File::create(world.join("level.dat")).unwrap(), Compression::fast());
            level.write_all(b"\x0a\x00\x00\x03\x00\x0bDataVersion").unwrap();
            level.write_all(&i32::to_be_bytes(version)).unwrap();
            level.finish().unwrap();
        }
        keep_newer_worlds_apart(&item).unwrap();
        assert!(!item.folder().join("saves/Casa").exists() && item.folder().join("saves-26.4.1/Casa").is_dir());
        assert!(item.folder().join("saves/Sítio").is_dir());
        fs::create_dir_all(item.folder().join("saves/Vila")).unwrap();
        keep_newer_worlds_apart(&item).unwrap();
        assert!(item.folder().join("saves/Vila").is_dir());
        paths::delete_quietly(&item.folder());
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
