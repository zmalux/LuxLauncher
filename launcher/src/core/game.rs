//! Downloads the game from Mojang and starts it with the right Java.

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::Value;

use super::account::Session;
use super::http::{self, Hash, Item};
use super::installation::Installation;
use super::job::{Job, Result};
use super::settings::{self, Settings};
use super::{NAME, VERSION, lock, paths, versions};

pub const OS: &str = if cfg!(windows) { "windows" } else { "linux" };
const JAVA_LIST: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
const JAVA_SYSTEM: &str = if cfg!(windows) { "windows-x64" } else { "linux" };
const LIBRARIES: &str = "https://libraries.minecraft.net/";

/// A version file and the ones it is built on, from the most specific to the game itself.
pub struct Profile {
    id: String,
    chain: Vec<Value>,
}

#[derive(Default)]
struct Features {
    demo: bool,
}

impl Profile {
    /// Reads a profile, getting the game's own file from Mojang when it is missing or was published again.
    pub fn load(id: &str) -> Result<Self> {
        let mut chain: Vec<Value> = Vec::new();
        let mut next = Some(id.to_string());
        while let Some(id) = next {
            if chain.len() > 8 {
                return Err("Os arquivos desta versão apontam uns para os outros sem fim.".into());
            }
            let file = version_file(&id)?;
            next = file["inheritsFrom"].as_str().map(Into::into);
            chain.push(file);
        }
        Ok(Self { id: id.into(), chain })
    }

    fn first(&self, name: &str) -> Option<&Value> {
        self.chain.iter().map(|x| &x[name]).find(|x| !x.is_null())
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.first(name).and_then(Value::as_str)
    }

    pub fn jar(&self) -> PathBuf {
        paths::version_file(self.text("jar").unwrap_or(&self.id), "jar")
    }

    /// The list of its sounds, languages and icons.
    pub fn asset_index(&self) -> Result<PathBuf> {
        paths::inside(&paths::minecraft().join("assets/indexes"), &format!("{}.json", self.assets()))
    }

    fn libraries(&self) -> Vec<Library> {
        self.chain.iter().flat_map(|x| x["libraries"].as_array().into_iter().flatten()).filter(|x| x["clientreq"] != false && allowed(&x["rules"], &Features::default())).filter_map(Library::read).collect()
    }

    fn java_component(&self) -> &str {
        self.first("javaVersion").and_then(|x| x["component"].as_str()).unwrap_or("jre-legacy")
    }

    fn assets(&self) -> &str {
        self.first("assetIndex").and_then(|x| x["id"].as_str()).or(self.text("assets")).unwrap_or("legacy")
    }

    fn natives(&self) -> PathBuf {
        paths::versions().join(&self.id).join("natives")
    }
}

fn version_file(id: &str) -> Result<Value> {
    let path = paths::version_file(id, "json");
    // Without the list, what is on the disk still plays.
    if let Some(known) = versions::get().ok().as_ref().and_then(|x| x.find(id)) {
        let hash = Hash::Sha1(known.sha1.clone());
        if !path.is_file() || !hash.matches(&path)? {
            match http::download(&known.url, &path, &hash, &Job::quiet(), &|_, _| {}) {
                Err(error) if !path.is_file() => return Err(error),
                _ => {}
            }
        }
    }
    let data = fs::read(&path).map_err(|_| format!("A versão {id} não está instalada, e não foi possível baixá-la."))?;
    Ok(serde_json::from_slice(&data)?)
}

/// Whether Mojang's rules let something be used on this PC.
fn allowed(rules: &Value, features: &Features) -> bool {
    let Some(rules) = rules.as_array().filter(|x| !x.is_empty()) else { return true };
    let applies = |rule: &&Value| {
        let os = &rule["os"];
        let same_os = os["name"].as_str().is_none_or(|x| x == OS)
            && os["arch"].as_str().is_none_or(|x| x == std::env::consts::ARCH || (x == "x64" && cfg!(target_arch = "x86_64")))
            // Only "^10\\." is ever asked for, and every Windows this runs on answers to it.
            && os["version"].as_str().is_none_or(|x| cfg!(windows) && x.contains("10"));
        same_os
            && rule["features"].as_object().is_none_or(|x| {
                x.iter().all(|(name, wanted)| {
                    let have = match name.as_str() {
                        "is_demo_user" => features.demo,
                        "has_custom_resolution" => true,
                        _ => false,
                    };
                    wanted == have
                })
            })
    };
    rules.iter().filter(applies).next_back().is_some_and(|x| x["action"] == "allow")
}

struct Download {
    path: String,
    /// Empty when nobody publishes it: the installer of the loader makes it.
    url: String,
    hash: Hash,
    size: u64,
}

struct Library {
    /// The name without its version: a newer edition replaces an older one.
    key: String,
    jar: Option<Download>,
    natives: Option<Download>,
    exclude: Vec<String>,
}

/// Where Maven keeps `group:name:version:classifier@extension`.
pub fn maven_path(name: &str, classifier: Option<&str>) -> Option<String> {
    let (name, extension) = name.split_once('@').unwrap_or((name, "jar"));
    let parts: Vec<&str> = name.split(':').collect();
    let [group, artifact, version, rest @ ..] = &parts[..] else { return None };
    let suffix: String = rest.iter().copied().chain(classifier).map(|x| format!("-{x}")).collect();
    Some(format!("{}/{artifact}/{version}/{artifact}-{version}{suffix}.{extension}", group.replace('.', "/")))
}

impl Library {
    fn read(library: &Value) -> Option<Self> {
        let name = library["name"].as_str()?;
        let mut parts: Vec<&str> = name.split(':').collect();
        if parts.len() > 2 {
            parts.remove(2);
        }
        let server = library["url"].as_str().filter(|x| !x.is_empty()).unwrap_or(LIBRARIES);
        let make = |file: &Value, classifier: Option<&str>| {
            let path = file["path"].as_str().map(Into::into).or_else(|| maven_path(name, classifier))?;
            let url = match file["url"].as_str() {
                Some(url) if url.ends_with('/') => format!("{url}{path}"),
                Some(url) => url.into(),
                None => format!("{}/{path}", server.trim_end_matches('/')),
            };
            Some(Download { path, url: url.replacen("http://", "https://", 1), hash: Hash::sha1(&file["sha1"]), size: file["size"].as_u64().unwrap_or(0) })
        };
        let downloads = &library["downloads"];
        let system = library["natives"][OS].as_str().map(|x| x.replace("${arch}", "64"));
        let jar = if downloads["artifact"].is_object() {
            make(&downloads["artifact"], None)
        } else if library["natives"].is_null() {
            // Fabric writes the hash beside the name; its `url` is only the server.
            make(&serde_json::json!({ "sha1": library["sha1"], "size": library["size"] }), None)
        } else {
            None
        };
        let natives = system.and_then(|x| make(&downloads["classifiers"][&x], Some(&x)));
        let exclude = library["extract"]["exclude"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(Into::into)).collect();
        Some(Self { key: parts.join(":"), jar, natives, exclude })
    }
}

/// Whether a file is there whole. Comparing sizes is enough after the download checked its hash.
fn is_ready(path: &Path, size: u64) -> bool {
    path.metadata().is_ok_and(|x| x.is_file() && (size == 0 || x.len() == size))
}

/// Downloads what a profile needs to start.
pub fn install(id: &str, job: &Job) -> Result<Profile> {
    job.say("Verificando os arquivos do Minecraft...");
    let profile = Profile::load(id)?;
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut want = |target: PathBuf, file: Download| {
        if !file.url.is_empty() && !is_ready(&target, file.size) && seen.insert(target.clone()) {
            items.push(Item { url: file.url, target, hash: file.hash, size: file.size });
        }
    };

    if let Some(client) = profile.first("downloads").map(|x| &x["client"]).filter(|x| x.is_object()) {
        let (jar, size) = (profile.jar(), client["size"].as_u64().unwrap_or(0));
        // The loaders keep a copy of the game's jar under their own name.
        let original = profile.chain.last().and_then(|x| x["id"].as_str()).map(|x| paths::version_file(x, "jar"));
        if let Some(original) = original.filter(|x| *x != jar && !is_ready(&jar, size) && size > 0 && is_ready(x, size)) {
            paths::parent(&jar)?;
            fs::copy(original, &jar)?;
        }
        want(jar, Download { path: String::new(), url: client["url"].as_str().unwrap_or_default().into(), hash: Hash::sha1(&client["sha1"]), size });
    }
    for library in profile.libraries() {
        for file in [library.jar, library.natives].into_iter().flatten() {
            want(paths::inside(&paths::libraries(), &file.path)?, file);
        }
    }
    if let Some(log) = profile.first("logging").map(|x| &x["client"]["file"]).filter(|x| x.is_object()) {
        let target = log_file(log)?;
        want(target, Download { path: String::new(), url: log["url"].as_str().unwrap_or_default().into(), hash: Hash::sha1(&log["sha1"]), size: log["size"].as_u64().unwrap_or(0) });
    }

    let index = install_index(&profile, job)?;
    let objects = index["objects"].as_object();
    let folder = paths::minecraft().join("assets/objects");
    for object in objects.into_iter().flat_map(|x| x.values()) {
        let hash = object["hash"].as_str().filter(|x| x.len() == 40 && x.bytes().all(|b| b.is_ascii_hexdigit())).ok_or("A lista de sons e texturas veio com um nome inválido.")?;
        let place = format!("{}/{hash}", &hash[..2]);
        want(
            folder.join(&hash[..2]).join(hash),
            Download { path: String::new(), url: format!("https://resources.download.minecraft.net/{place}"), hash: Hash::Sha1(hash.into()), size: object["size"].as_u64().unwrap_or(0) },
        );
    }
    let java = java_files(profile.java_component(), job)?;
    items.extend(java.into_iter().filter(|x| !is_ready(&x.target, x.size)));
    http::download_all(&items, job, "Baixando Minecraft")?;

    // Versions up to 1.7 look for their sounds by name.
    let named = if index["virtual"] == true {
        Some(paths::minecraft().join("assets/virtual/legacy"))
    } else if index["map_to_resources"] == true {
        Some(paths::minecraft().join("resources"))
    } else {
        None
    };
    if let Some(named) = named {
        for (name, object) in objects.into_iter().flatten() {
            let target = paths::inside(&named, name)?;
            let hash = object["hash"].as_str().unwrap_or_default();
            if !is_ready(&target, object["size"].as_u64().unwrap_or(0)) {
                paths::parent(&target)?;
                fs::copy(folder.join(&hash[..2]).join(hash), &target)?;
            }
        }
    }
    #[cfg(unix)]
    make_runnable(&java_program(profile.java_component()));
    Ok(profile)
}

#[cfg(unix)]
fn make_runnable(program: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(program, fs::Permissions::from_mode(0o755));
}

fn log_file(file: &Value) -> Result<PathBuf> {
    let name = file["id"].as_str().unwrap_or("client");
    paths::inside(&paths::minecraft().join("assets/log_configs"), &if name.ends_with(".xml") { name.to_string() } else { format!("{name}.xml") })
}

fn install_index(profile: &Profile, job: &Job) -> Result<Value> {
    let Some(index) = profile.first("assetIndex") else { return Ok(Value::Null) };
    let path = paths::inside(&paths::minecraft().join("assets/indexes"), &format!("{}.json", index["id"].as_str().unwrap_or("legacy")))?;
    let hash = Hash::sha1(&index["sha1"]);
    if (!path.is_file() || !hash.matches(&path)?)
        && let Err(error) = http::download(index["url"].as_str().unwrap_or_default(), &path, &hash, job, &|_, _| {})
        && !(error.is_offline() && path.is_file())
    {
        return Err(error);
    }
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

/// The first of `names` that an installed version has among its assets.
pub fn asset(id: &str, names: &[&str]) -> Option<PathBuf> {
    let version: Value = serde_json::from_slice(&fs::read(paths::version_file(id, "json")).ok()?).ok()?;
    let index = Profile { id: id.into(), chain: vec![version] }.asset_index().ok()?;
    let index: Value = serde_json::from_slice(&fs::read(index).ok()?).ok()?;
    let hash = names.iter().find_map(|x| index["objects"][x]["hash"].as_str())?;
    let file = paths::inside(&paths::minecraft().join("assets/objects"), &format!("{}/{hash}", hash.get(..2)?)).ok()?;
    file.is_file().then_some(file)
}

// Java

fn java_folder(component: &str) -> PathBuf {
    paths::minecraft().join("runtime").join(JAVA_SYSTEM).join(component)
}

fn java_program(component: &str) -> PathBuf {
    java_folder(component).join("bin").join(if cfg!(windows) { "javaw.exe" } else { "java" })
}

/// The files of one of Mojang's Javas. The list stays beside them, so playing does not ask for it again.
fn java_files(component: &str, job: &Job) -> Result<Vec<Item>> {
    let folder = java_folder(component);
    let kept = folder.join("lux-files.json");
    let files: Value = match fs::read(&kept).ok().and_then(|x| serde_json::from_slice(&x).ok()) {
        Some(files) => files,
        None => {
            job.say("Verificando o Java...");
            let found = http::json(JAVA_LIST).and_then(|list| {
                let list = &list[JAVA_SYSTEM];
                let url = list[component][0]["manifest"]["url"].as_str().ok_or_else(|| format!("A Mojang não publica o Java desta versão ({component})."))?;
                http::json(url)
            });
            match found {
                Ok(files) => {
                    paths::write_atomically(&kept, serde_json::to_vec(&files)?)?;
                    files
                }
                Err(error) if error.is_offline() && java_program(component).is_file() => return Ok(Vec::new()),
                Err(error) => return Err(error),
            }
        }
    };
    let mut items = Vec::new();
    for (name, file) in files["files"].as_object().into_iter().flatten().filter(|x| x.1["type"] == "file") {
        let raw = &file["downloads"]["raw"];
        items.push(Item { url: raw["url"].as_str().unwrap_or_default().into(), target: paths::inside(&folder, name)?, hash: Hash::sha1(&raw["sha1"]), size: raw["size"].as_u64().unwrap_or(0) });
    }
    Ok(items)
}

/// The Java of an installed profile.
pub fn java(profile: &Profile) -> Result<PathBuf> {
    let program = java_program(profile.java_component());
    if program.is_file() { Ok(program) } else { Err("O Java desta versão não foi encontrado.".into()) }
}

/// Runs a Java program to its end and returns its code and what it said.
pub fn run_java(java: &Path, folder: &Path, arguments: &[&str], job: &Job) -> Result<(i32, String)> {
    let mut command = Command::new(java);
    command.current_dir(folder).args(arguments);
    run(command, job, |_| {})
}

/// Runs a program without a window. `line` hears each line of its normal output as it comes.
pub fn run(mut command: Command, job: &Job, line: impl Fn(&str)) -> Result<(i32, String)> {
    crate::system::hide_window(&mut command);
    let mut child = command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (output, errors) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let child = Mutex::new(child);
    let finished = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Reading waits for the program, so another thread watches for the player giving up.
        scope.spawn(|| {
            while !finished.load(std::sync::atomic::Ordering::Relaxed) {
                if job.is_cancelled() {
                    let _ = lock(&child).kill();
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        });
        let errors = scope.spawn(move || {
            let mut text = Vec::new();
            let _ = BufReader::new(errors).read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        });
        let mut text = String::new();
        lines(output, |x| {
            line(x);
            text.push_str(x);
            text.push('\n');
        });
        text.push_str(&errors.join().unwrap_or_default());
        finished.store(true, std::sync::atomic::Ordering::Relaxed);
        let code = lock(&child).wait()?.code().unwrap_or(-1);
        job.check()?;
        Ok((code, text))
    })
}

fn lines(input: impl Read, mut each: impl FnMut(&str)) {
    let mut reader = BufReader::new(input);
    let mut line = Vec::new();
    while reader.read_until(b'\n', &mut line).is_ok_and(|x| x > 0) {
        each(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']));
        line.clear();
    }
}

// Starting

/// Downloads what is missing and opens the game.
pub fn start(item: &Installation, session: &Session, settings: &Settings, job: &Job, demo: bool) -> Result<GameRun> {
    fs::create_dir_all(item.folder())?;
    let profile = install(&item.profile, job)?;
    job.say("Abrindo o jogo...");
    let natives = profile.natives();
    extract_natives(&profile, &natives)?;
    let mut command = Command::new(java(&profile)?);
    command.current_dir(item.folder()).args(arguments(&profile, item, session, settings, demo));
    GameRun::start(command, &item.folder().join("launcher-logs"), None)
}

fn extract_natives(profile: &Profile, folder: &Path) -> Result<()> {
    fs::create_dir_all(folder)?;
    for library in profile.libraries() {
        let Some(file) = &library.natives else { continue };
        let mut zip = zip::ZipArchive::new(BufReader::new(File::open(paths::inside(&paths::libraries(), &file.path)?)?))?;
        for index in 0..zip.len() {
            let mut entry = zip.by_index(index)?;
            let name = entry.name()?.into_owned();
            if entry.is_dir() || library.exclude.iter().any(|x| name.starts_with(x.as_str())) {
                continue;
            }
            let target = paths::inside(folder, &name)?;
            // Another game that is open holds the same file, which is already right.
            if is_ready(&target, entry.size()) {
                continue;
            }
            paths::parent(&target)?;
            std::io::copy(&mut entry, &mut File::create(target)?)?;
        }
    }
    Ok(())
}

fn arguments(profile: &Profile, item: &Installation, session: &Session, settings: &Settings, demo: bool) -> Vec<String> {
    let features = Features { demo };
    let folder = |path: &Path| path.to_string_lossy().into_owned();
    let mut keys = HashSet::new();
    let separator = if cfg!(windows) { ";" } else { ":" };
    let mut classpath: Vec<String> = profile
        .libraries()
        .into_iter()
        .filter_map(|x| x.jar.filter(|_| keys.insert(x.key)))
        .filter_map(|x| paths::inside(&paths::libraries(), &x.path).ok())
        .map(|x| folder(&x))
        .collect();
    classpath.push(folder(&profile.jar()));

    let assets = paths::minecraft().join("assets");
    let words: HashMap<&str, String> = HashMap::from([
        ("library_directory", folder(&paths::libraries())),
        ("natives_directory", folder(&profile.natives())),
        ("launcher_name", NAME.into()),
        ("launcher_version", VERSION.into()),
        ("classpath_separator", separator.into()),
        ("classpath", classpath.join(separator)),
        ("auth_player_name", session.name.clone()),
        ("version_name", profile.id.clone()),
        ("game_directory", folder(&item.folder())),
        ("assets_root", folder(&assets)),
        ("assets_index_name", profile.assets().into()),
        ("auth_uuid", session.id.clone()),
        ("auth_access_token", session.token.clone()),
        ("auth_session", session.token.clone()),
        ("user_properties", "{}".into()),
        ("auth_xuid", session.xuid.clone()),
        ("clientid", String::new()),
        ("user_type", if session.is_online() { "msa" } else { "legacy" }.into()),
        ("game_assets", folder(&assets.join("virtual/legacy"))),
        ("version_type", NAME.into()),
        ("resolution_width", settings.screen_width.to_string()),
        ("resolution_height", settings.screen_height.to_string()),
        ("path", profile.first("logging").and_then(|x| log_file(&x["client"]["file"]).ok()).map(|x| folder(&x)).unwrap_or_default()),
    ]);

    let mut all: Vec<String> = Vec::new();
    // The game's own arguments come first, then the loader's.
    let written = |kind: &str| -> Vec<String> {
        profile.chain.iter().rev().flat_map(|x| x["arguments"][kind].as_array().into_iter().flatten()).flat_map(|x| values(x, &features)).collect()
    };
    let java = written("jvm");
    if java.is_empty() {
        if cfg!(windows) {
            all.extend(["-XX:HeapDumpPath=MojangTricksIntelDriversForPerformance_javaw.exe_minecraft.exe.heapdump", "-Dos.name=Windows 10", "-Dos.version=10.0"].map(String::from));
        }
    }
    all.extend(java);
    all.extend(["-XX:+UnlockExperimentalVMOptions", "-XX:+UseG1GC", "-XX:G1NewSizePercent=20", "-XX:G1ReservePercent=20", "-XX:MaxGCPauseMillis=50", "-XX:G1HeapRegionSize=16M", "-Dlog4j2.formatMsgNoLookups=true"].map(String::from));
    all.extend(split_arguments(item.jvm_arguments.as_deref().unwrap_or(&settings.jvm_arguments)));
    let has = |all: &[String], start: &str| all.iter().any(|x| x.starts_with(start));
    if !has(&all, "-Djava.library.path") {
        all.push("-Djava.library.path=${natives_directory}".into());
    }
    if !all.iter().any(|x| x == "-cp" || x == "-classpath") {
        all.extend(["-cp".into(), "${classpath}".into()]);
    }
    let memory = item.maximum_ram_mb.unwrap_or(settings.maximum_ram_mb).clamp(1024, settings::total_ram().max(1024));
    if !has(&all, "-Xmx") {
        all.push(format!("-Xmx{memory}m"));
    }
    if !has(&all, "-Xms") {
        all.push(format!("-Xms{}m", memory.min(512)));
    }
    if let Some(argument) = profile.first("logging").and_then(|x| x["client"]["argument"].as_str()) {
        all.push(argument.into());
    }
    all.push(profile.text("mainClass").unwrap_or("net.minecraft.client.main.Main").into());

    let game = match profile.text("minecraftArguments") {
        Some(old) => old.split(' ').filter(|x| !x.is_empty()).map(Into::into).chain(written("game")).collect(),
        None => written("game"),
    };
    let game_start = all.len();
    all.extend(game);
    if demo && !all[game_start..].iter().any(|x| x == "--demo") {
        all.push("--demo".into());
    }
    if !all[game_start..].iter().any(|x| x == "--width") {
        all.extend(["--width".into(), "${resolution_width}".into(), "--height".into(), "${resolution_height}".into()]);
    }
    if settings.full_screen {
        all.push("--fullscreen".into());
    }
    all.iter().map(|x| fill(x, &words)).collect()
}

/// An argument is a text, or some texts with the rules for using them.
fn values(argument: &Value, features: &Features) -> Vec<String> {
    let strings = |value: &Value| match value {
        Value::String(text) => vec![text.clone()],
        Value::Array(items) => items.iter().filter_map(|x| x.as_str().map(Into::into)).collect(),
        _ => Vec::new(),
    };
    if argument.is_object() {
        if allowed(&argument["rules"], features) { strings(if argument["value"].is_null() { &argument["values"] } else { &argument["value"] }) } else { Vec::new() }
    } else {
        strings(argument)
    }
}

fn fill(text: &str, words: &HashMap<&str, String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find('}') else { break };
        match words.get(&rest[2..end]) {
            Some(value) => out.push_str(value),
            None => out.push_str(&rest[..=end]),
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

/// Splits what the player typed as a command line does, with quotes around names that have spaces.
fn split_arguments(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let (mut word, mut quoted, mut started) = (String::new(), false, false);
    for letter in text.chars() {
        match letter {
            '"' => (quoted, started) = (!quoted, true),
            x if x.is_whitespace() && !quoted => {
                if started || !word.is_empty() {
                    found.push(std::mem::take(&mut word));
                }
                started = false;
            }
            x => word.push(x),
        }
    }
    if started || !word.is_empty() {
        found.push(word);
    }
    found
}

// A running game

/// One open game: its log without session tokens, and how it ended.
pub struct GameRun {
    child: Child,
    pub log: PathBuf,
    started: Instant,
    readers: Vec<std::thread::JoinHandle<()>>,
    tail: Arc<Mutex<VecDeque<String>>>,
}

impl GameRun {
    /// `input` is a text for the game's standard input, such as the account of the version in Rust.
    pub fn start(mut command: Command, logs: &Path, input: Option<String>) -> Result<Self> {
        crate::system::hide_window(&mut command);
        fs::create_dir_all(logs)?;
        let mut old: Vec<PathBuf> = paths::list(logs).into_iter().filter(|x| x.extension().is_some_and(|x| x == "log")).collect();
        old.sort();
        for file in old.iter().rev().skip(9) {
            let _ = fs::remove_file(file);
        }
        command.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|x| format!("O jogo não abriu. ({x})"))?;
        if let (Some(input), Some(mut pipe)) = (input, child.stdin.take()) {
            // A game that closed already has nothing to read; its code tells why.
            let _ = pipe.write_all(input.as_bytes());
        }
        let log = logs.join(format!("{}.log", crate::system::moment()));
        let file = Arc::new(Mutex::new(File::create(&log).ok()));
        let tail = Arc::new(Mutex::new(VecDeque::new()));
        let outputs: [Box<dyn Read + Send>; 2] = [Box::new(child.stdout.take().unwrap()), Box::new(child.stderr.take().unwrap())];
        let readers = outputs
            .into_iter()
            .map(|output| {
                let (file, tail) = (file.clone(), tail.clone());
                // Always reads the game's output, even when the log can't be written: a full pipe would freeze the game.
                std::thread::spawn(move || {
                    lines(output, |line| {
                        let line = redact(line);
                        if let Some(file) = &mut *lock(&file) {
                            let _ = writeln!(file, "{line}");
                        }
                        let mut tail = lock(&tail);
                        tail.push_back(line);
                        if tail.len() > 30 {
                            tail.pop_front();
                        }
                    })
                })
            })
            .collect();
        Ok(Self { child, log, started: Instant::now(), readers, tail })
    }

    /// The last lines the game wrote.
    pub fn tail(&self) -> String {
        lock(&self.tail).iter().cloned().collect::<Vec<_>>().join("\n")
    }

    pub fn is_open(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// Waits for the game to close. Returns its code and how many seconds it was open.
    pub fn wait(mut self) -> (i32, i64) {
        let code = self.child.wait().ok().and_then(|x| x.code()).unwrap_or(-1);
        let played = self.started.elapsed().as_secs() as i64;
        for reader in self.readers {
            let _ = reader.join();
        }
        (code, played)
    }
}

const REMOVED: &str = "[token removido]";

/// Hides session tokens from the logs, which players paste when they ask for help.
pub fn redact(line: &str) -> String {
    let mut line = line.to_string();
    for start in ["--accesstoken", "accesstoken", "access_token", "authorization: bearer", "session id is"] {
        let mut from = 0;
        while let Some(found) = line.get(from..).and_then(|x| x.to_ascii_lowercase().find(start)) {
            let after = from + found + start.len();
            let skipped = line[after..].len() - line[after..].trim_start_matches(|x: char| x.is_whitespace() || matches!(x, ',' | '"' | '\'' | ':' | '=')).len();
            let value = after + skipped;
            let end = value + line[value..].find(|x: char| x.is_whitespace() || matches!(x, '"' | ',' | ')')).unwrap_or(line.len() - value);
            if skipped > 0 && end > value {
                line.replace_range(value..end, REMOVED);
                from = value + REMOVED.len();
            } else {
                from = after;
            }
        }
    }
    // Any other token in the format of the web: three parts, and the first starts with {" encoded.
    let mut from = 0;
    while let Some(found) = line[from..].find("eyJ") {
        let start = from + found;
        let end = start + line[start..].find(|x: char| !(x.is_ascii_alphanumeric() || matches!(x, '.' | '-' | '_'))).unwrap_or(line.len() - start);
        if line[start..end].matches('.').count() >= 2 {
            line.replace_range(start..end, REMOVED);
            from = start + REMOVED.len();
        } else {
            from = end;
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn profile(chain: Vec<Value>) -> Profile {
        Profile { id: chain[0]["id"].as_str().unwrap().into(), chain }
    }

    #[test]
    fn rules_are_the_ones_of_the_official_launcher() {
        let none = Features::default();
        let other = if OS == "windows" { "linux" } else { "windows" };
        assert!(allowed(&Value::Null, &none));
        assert!(allowed(&json!([{"action": "allow", "os": {"name": OS}}]), &none));
        assert!(!allowed(&json!([{"action": "allow", "os": {"name": other}}]), &none));
        assert!(allowed(&json!([{"action": "allow"}, {"action": "disallow", "os": {"name": "osx"}}]), &none));
        assert!(!allowed(&json!([{"action": "allow", "features": {"is_demo_user": true}}]), &none));
        assert!(allowed(&json!([{"action": "allow", "features": {"is_demo_user": true}}]), &Features { demo: true }));
        assert!(!allowed(&json!([{"action": "allow", "features": {"has_quick_plays_support": true}}]), &none));
        assert!(!allowed(&json!([{"action": "allow", "os": {"arch": "x86"}}]), &none));
    }

    #[test]
    fn libraries_come_from_where_each_loader_says() {
        let fabric = Library::read(&json!({"name": "net.fabricmc:fabric-loader:0.16.0", "url": "https://maven.fabricmc.net/", "sha1": "ab", "size": 5})).unwrap();
        let jar = fabric.jar.unwrap();
        assert_eq!(jar.url, "https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.0/fabric-loader-0.16.0.jar");
        assert_eq!((fabric.key.as_str(), jar.hash), ("net.fabricmc:fabric-loader", Hash::Sha1("ab".into())));
        let made = Library::read(&json!({"name": "net.minecraftforge:forge:1.20.1-47.4.0:client", "downloads": {"artifact": {"path": "a/b.jar", "url": "", "sha1": "cd", "size": 1}}})).unwrap();
        assert!(made.jar.unwrap().url.is_empty() && made.key == "net.minecraftforge:forge:client");
        let native = format!("natives-{OS}");
        let old = Library::read(&json!({"name": "org.lwjgl.lwjgl:lwjgl-platform:2.9.4", "natives": {OS: native}, "extract": {"exclude": ["META-INF/"]}, "downloads": {"classifiers": {&native: {"path": "p.jar", "url": "https://x/p.jar", "sha1": "ef", "size": 2}}}})).unwrap();
        assert!(old.jar.is_none() && old.natives.unwrap().path == "p.jar" && old.exclude == ["META-INF/"]);
        assert_eq!(maven_path("a.b:c:1:d@zip", None).unwrap(), "a/b/c/1/c-1-d.zip");
    }

    #[test]
    fn arguments_join_the_game_and_the_loader() {
        let loader = json!({"id": "loader", "inheritsFrom": "1.20.1", "mainClass": "Loader", "libraries": [{"name": "g:a:2"}], "arguments": {"jvm": ["-Dloader=${version_name}"], "game": ["--mod"]}});
        let game = json!({"id": "1.20.1", "mainClass": "Game", "libraries": [{"name": "g:a:1"}, {"name": "g:b:1"}], "assetIndex": {"id": "5"},
            "arguments": {"jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"], "game": ["--accessToken", "${auth_access_token}", {"rules": [{"action": "allow", "features": {"is_demo_user": true}}], "value": "--demo"}]}});
        let item = Installation { id: "a".into(), jvm_arguments: Some("-Da=\"b c\" -Xmx3G".into()), ..Default::default() };
        let all = arguments(&profile(vec![loader, game]), &item, &Session::offline("Lua"), &Settings::default(), false);
        let main = all.iter().position(|x| x == "Loader").unwrap();
        assert!(all[..main].contains(&"-Dloader=loader".into()) && all[..main].contains(&"-Da=b c".into()) && all[..main].contains(&"-Xmx3G".into()));
        assert_eq!(all.iter().filter(|x| x.starts_with("-Xmx")).count(), 1);
        let classpath = &all[all.iter().position(|x| x == "-cp").unwrap() + 1];
        assert!(classpath.contains("a-2.jar") && !classpath.contains("a-1.jar") && classpath.contains("b-1.jar") && classpath.ends_with("loader.jar"));
        assert!(all[main..].contains(&"--mod".into()) && !all.contains(&"--demo".into()) && !all.iter().any(|x| x.contains("${")));
    }

    #[test]
    fn old_versions_keep_their_single_line_of_arguments() {
        let forge = json!({"id": "f", "inheritsFrom": "1.8.9", "mainClass": "L", "minecraftArguments": "--username ${auth_player_name} --tweakClass T"});
        let game = json!({"id": "1.8.9", "mainClass": "M", "minecraftArguments": "--username ${auth_player_name}"});
        let all = arguments(&profile(vec![forge, game]), &Installation::default(), &Session::offline("Lua"), &Settings::default(), false);
        assert_eq!(all.iter().filter(|x| *x == "--username").count(), 1);
        assert!(all.contains(&"T".into()) && all.contains(&"Lua".into()) && all.contains(&"-cp".into()));
    }

    #[test]
    fn logs_never_show_a_token() {
        for line in ["--accessToken SECRET --version 1", "--accessToken, SECRET, --uuid", "(Session ID is token:SECRET:abc)", "{\"access_token\":\"SECRET\"}", "Authorization: Bearer SECRET"] {
            assert!(!redact(line).contains("SECRET"), "{}", redact(line));
        }
        assert!(!redact("x eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJzIn0.c2ln y").contains("eyJ"));
        assert_eq!(redact("[12:00:00] Loading 25 mods, olá"), "[12:00:00] Loading 25 mods, olá");
    }
}
