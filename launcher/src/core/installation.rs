//! The player's installations. Worlds, mods and options of each one live in its own folder.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use super::job::Result;
use super::{lock, paths, rust_game};

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
pub enum Loader {
    #[default]
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    NeoForge,
    OptiFine,
    Rust,
}

impl Loader {
    pub const ALL: [Loader; 7] = [Self::Vanilla, Self::Fabric, Self::Forge, Self::NeoForge, Self::Quilt, Self::OptiFine, Self::Rust];

    pub fn name(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::Forge => "Forge",
            Self::NeoForge => "NeoForge",
            Self::OptiFine => "OptiFine",
            Self::Rust => "Rust",
        }
    }

    pub fn runs_mods(self) -> bool {
        matches!(self, Self::Fabric | Self::Quilt | Self::Forge | Self::NeoForge)
    }
}

fn now() -> OffsetDateTime {
    let now = OffsetDateTime::now_utc();
    now.to_offset(offset())
}

/// The clock of this PC, read once.
pub fn offset() -> UtcOffset {
    static OFFSET: OnceLock<UtcOffset> = OnceLock::new();
    *OFFSET.get_or_init(|| UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC))
}

pub fn date(when: OffsetDateTime) -> String {
    let when = when.to_offset(offset());
    format!("{:02}/{:02}/{}", when.day(), when.month() as u8, when.year())
}

pub fn date_and_time(when: OffsetDateTime) -> String {
    let local = when.to_offset(offset());
    format!("{} {:02}:{:02}", date(when), local.hour(), local.minute())
}

/// Today as file names write it: 2026-12-29.
pub fn today() -> String {
    let now = now();
    format!("{}-{:02}-{:02}", now.year(), now.month() as u8, now.day())
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Installation {
    pub id: String,
    pub name: String,
    /// Folder inside Minecraft/versions that starts this installation.
    pub profile: String,
    pub minecraft: String,
    pub loader: Loader,
    /// release, snapshot, old_beta or old_alpha.
    pub channel: String,
    /// Moves to the newest release by itself.
    pub follows_latest: bool,
    pub created: String,
    pub last_played: Option<String>,
    pub seconds_played: i64,
    /// Memory only for this installation. Nothing uses the one in Ajustes.
    pub maximum_ram_mb: Option<i32>,
    pub jvm_arguments: Option<String>,
}

impl Default for Installation {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            profile: String::new(),
            minecraft: String::new(),
            loader: Loader::Vanilla,
            channel: "release".into(),
            follows_latest: false,
            created: stamp(),
            last_played: None,
            seconds_played: 0,
            maximum_ram_mb: None,
            jvm_arguments: None,
        }
    }
}

pub fn stamp() -> String {
    now().format(&Rfc3339).unwrap_or_default()
}

fn moment(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

pub const PICTURE: &str = "lux-icon.png";

impl Installation {
    pub fn folder(&self) -> PathBuf {
        paths::instances().join(&self.id)
    }

    pub fn picture(&self) -> PathBuf {
        self.folder().join(PICTURE)
    }

    pub fn is_rust(&self) -> bool {
        self.loader == Loader::Rust
    }

    /// Always in the list, so it has no page to change or remove it.
    pub fn is_fixed(&self) -> bool {
        self.id == rust_game::MAIN
    }

    pub fn runs_mods(&self) -> bool {
        self.loader.runs_mods()
    }

    pub fn loader_text(&self) -> &'static str {
        if self.is_rust() { "Em Rust" } else { self.loader.name() }
    }

    pub fn mod_count(&self) -> usize {
        paths::list(&self.folder().join("mods")).iter().filter(|x| x.extension().is_some_and(|e| e.eq_ignore_ascii_case("jar"))).count()
    }

    pub fn world_count(&self) -> usize {
        paths::list(&self.folder().join("saves")).iter().filter(|x| x.is_dir()).count()
    }

    pub fn channel_text(&self) -> &'static str {
        match self.channel.as_str() {
            "snapshot" => "Snapshot",
            "old_beta" => "Beta antiga",
            "old_alpha" => "Alpha antiga",
            _ => "Vanilla",
        }
    }

    pub fn subtitle(&self) -> String {
        let mut parts = Vec::new();
        if self.is_rust() {
            parts.push(format!("Minecraft {} em Rust", self.minecraft));
            if !rust_game::supports(&self.minecraft) {
                parts.push("ainda está sendo feito".into());
            } else if !rust_game::is_installed() {
                parts.push("instala na primeira vez que você jogar".into());
            }
        } else {
            parts.push(format!("{} {}", if self.loader == Loader::Vanilla { "Minecraft" } else { self.loader.name() }, self.minecraft));
        }
        if self.channel != "release" {
            parts.push(self.channel_text().to_lowercase());
        }
        if self.runs_mods() {
            match self.mod_count() {
                0 => {}
                1 => parts.push("1 mod".into()),
                count => parts.push(format!("{count} mods")),
            }
        }
        match self.world_count() {
            0 => {}
            1 => parts.push("1 mundo".into()),
            count => parts.push(format!("{count} mundos")),
        }
        parts.join(", ")
    }

    pub fn last_played_text(&self) -> String {
        if self.is_fixed() {
            return String::new();
        }
        let Some(when) = self.last_played.as_deref().and_then(moment) else { return "Ainda não jogado".into() };
        match (now().date() - when.to_offset(offset()).date()).whole_days() {
            ..=0 => "Jogado hoje".into(),
            1 => "Jogado ontem".into(),
            days @ 2..30 => format!("Jogado há {days} dias"),
            _ => format!("Jogado em {}", date(when)),
        }
    }

    pub fn time_played_text(&self) -> String {
        match self.seconds_played {
            ..60 => String::new(),
            seconds @ 60..3600 => format!("{} min de jogo", seconds / 60),
            seconds => format!("{} h de jogo", seconds / 3600),
        }
    }

    pub fn info(&self) -> String {
        [self.subtitle(), self.last_played_text(), self.time_played_text()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("    ")
    }
}

// The list

fn stored() -> &'static Mutex<Vec<Installation>> {
    static ITEMS: OnceLock<Mutex<Vec<Installation>>> = OnceLock::new();
    ITEMS.get_or_init(|| {
        let path = paths::root().join("installations.json");
        let mut items: Vec<Installation> = match std::fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|_| {
                let _ = std::fs::copy(&path, paths::with_suffix(&path, ".bak"));
                Vec::new()
            }),
            Err(_) => Vec::new(),
        };
        items.retain(|x| is_safe_id(&x.id) && x.id != rust_game::MAIN);
        // Until 2.2.0 this one was always in the list. Who played it keeps its worlds.
        const OLD: &str = "rust-26.3";
        if paths::instances().join(OLD).is_dir() && items.iter().all(|x| x.id != OLD) {
            items.push(Installation {
                id: OLD.into(),
                name: "Minecraft 26.3 em Rust".into(),
                profile: "26.3".into(),
                minecraft: "26.3".into(),
                loader: Loader::Rust,
                ..Default::default()
            });
        }
        Mutex::new(items)
    })
}

fn save(items: &[Installation]) -> Result<()> {
    paths::write_atomically(&paths::root().join("installations.json"), serde_json::to_vec_pretty(items)?)
}

/// The most recent first, and the one in Rust at the end.
pub fn all() -> Vec<Installation> {
    let mut items = recent();
    items.push(rust_game::main_installation());
    items
}

pub fn recent() -> Vec<Installation> {
    let mut items = lock(stored()).clone();
    items.sort_by_key(|x| std::cmp::Reverse(x.last_played.as_deref().and_then(moment).or_else(|| moment(&x.created))));
    items
}

pub fn find(id: &str) -> Option<Installation> {
    if id == rust_game::MAIN {
        return Some(rust_game::main_installation());
    }
    lock(stored()).iter().find(|x| x.id == id).cloned()
}

/// Changes one installation and saves the list.
pub fn change(id: &str, edit: impl FnOnce(&mut Installation)) -> Result<()> {
    let mut items = lock(stored());
    if let Some(item) = items.iter_mut().find(|x| x.id == id) {
        edit(item);
        save(&items)?;
    }
    Ok(())
}

pub fn add(name: &str, profile: &str, minecraft: &str, loader: Loader, channel: &str) -> Result<Installation> {
    let mut items = lock(stored());
    let item = Installation {
        id: new_id(&items, name),
        name: name.trim().into(),
        profile: profile.into(),
        minecraft: minecraft.into(),
        loader,
        channel: channel.into(),
        ..Default::default()
    };
    std::fs::create_dir_all(item.folder())?;
    items.push(item.clone());
    save(&items)?;
    Ok(item)
}

/// Gives a new player something to play, and keeps "Última versão" on the newest release.
pub fn follow_latest(release: &str) -> Result<()> {
    if lock(stored()).is_empty() {
        let item = add("Última versão", release, release, Loader::Vanilla, "release")?;
        change(&item.id, |x| x.follows_latest = true)?;
    }
    let mut items = lock(stored());
    let mut moved = false;
    for item in items.iter_mut().filter(|x| x.follows_latest && x.minecraft != release) {
        (item.profile, item.minecraft) = (release.into(), release.into());
        moved = true;
    }
    if moved { save(&items) } else { Ok(()) }
}

/// Takes the installation off the list and sends its folder to the Recycle Bin.
pub fn remove(id: &str) -> Result<()> {
    let folder = paths::instances().join(id);
    if folder.exists() {
        crate::system::recycle(&folder)?;
    }
    let mut items = lock(stored());
    items.retain(|x| x.id != id);
    save(&items)
}

fn new_id(items: &[Installation], name: &str) -> String {
    let mut safe = String::new();
    for letter in name.trim().chars() {
        if letter.is_ascii_alphanumeric() || matches!(letter, '.' | '_' | '-') {
            safe.push(letter);
        } else if !safe.ends_with('-') {
            safe.push('-');
        }
    }
    let safe = safe.trim_matches(['-', '.']);
    let safe = safe[..safe.len().min(48)].trim_end_matches('.');
    let safe = if safe.is_empty() { "instalacao" } else { safe };
    let taken = |id: &str| items.iter().any(|x| x.id.eq_ignore_ascii_case(id)) || paths::instances().join(id).exists();
    (1..).map(|n| if n == 1 { safe.to_string() } else { format!("{safe}-{n}") }).find(|x| !taken(x)).unwrap_or_default()
}

/// Registers a folder that already exists, such as one brought from KoshLauncher.
pub fn adopt(id: &str, profile: &str) -> Result<bool> {
    let mut items = lock(stored());
    if !is_safe_id(id) || items.iter().any(|x| x.id.eq_ignore_ascii_case(id)) {
        return Ok(false);
    }
    let (minecraft, loader) = describe(profile);
    items.push(Installation { id: id.into(), name: friendly(profile), profile: profile.into(), minecraft, loader, ..Default::default() });
    std::fs::create_dir_all(paths::instances().join(id))?;
    save(&items)?;
    Ok(true)
}

fn is_safe_id(id: &str) -> bool {
    !id.trim().is_empty() && Path::new(id).components().count() == 1 && !matches!(id, "." | "..") && !id.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*']) && !id.chars().any(char::is_control)
}

// Names of profiles

/// Pieces of the text that look like a game version: 1.20.1 or 26.4.1.
fn versions_in(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for piece in text.split(|c: char| !c.is_ascii_digit() && c != '.') {
        let numbers: Vec<&str> = piece.split('.').collect();
        let plain = matches!(numbers.len(), 2 | 3) && numbers.iter().all(|x| !x.is_empty());
        if plain && (numbers[0] == "1" || (numbers[0].len() == 2 && numbers[0].starts_with('2'))) {
            found.push(piece.to_string());
        }
    }
    found
}

/// The game version and loader that a profile's name says.
pub fn describe(profile: &str) -> (String, Loader) {
    let lower = profile.to_lowercase();
    let loader = [("neoforge", Loader::NeoForge), ("forge", Loader::Forge), ("quilt", Loader::Quilt), ("fabric", Loader::Fabric), ("optifine", Loader::OptiFine)]
        .into_iter()
        .find(|(word, _)| lower.contains(word))
        .map_or(Loader::Vanilla, |x| x.1);
    // fabric-loader-0.16.0-1.20.1 ends with the game version; 1.20.1-forge-47.4.0 starts with it.
    let last = matches!(loader, Loader::Fabric | Loader::Quilt) || lower.starts_with("kosh-");
    let mut found = versions_in(profile);
    let minecraft = if found.is_empty() { profile.into() } else if last { found.pop().unwrap() } else { found.remove(0) };
    (minecraft, loader)
}

/// The loader's own version, as modpacks write it.
pub fn edition(profile: &str, minecraft: &str) -> Option<String> {
    for loader in ["fabric-loader-", "quilt-loader-"] {
        if let Some(rest) = profile.strip_prefix(loader) {
            return rest.strip_suffix(&format!("-{minecraft}")).map(Into::into);
        }
    }
    if let Some(rest) = profile.strip_prefix("neoforge-") {
        return Some(rest.into());
    }
    // 1.20.1-forge-47.4.0 and 1.8.9-forge1.8.9-11.15.1.2318-1.8.9
    let start = profile.to_lowercase().find("forge")? + "forge".len();
    let rest = profile[start..].trim_start_matches('-');
    let rest = rest.strip_prefix(&format!("{minecraft}-")).unwrap_or(rest);
    let edition: String = rest.chars().take_while(|x| x.is_ascii_digit() || *x == '.').collect();
    (!edition.is_empty()).then_some(edition)
}

fn friendly(profile: &str) -> String {
    let (minecraft, loader) = describe(profile);
    if profile.to_lowercase().starts_with("kosh-") {
        return profile[5..].replace(&format!("-{minecraft}"), "").replace('-', " ");
    }
    if loader == Loader::Vanilla { minecraft } else { format!("{} {minecraft}", loader.name()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_say_their_version_and_loader() {
        for (profile, minecraft, loader, edited) in [
            ("1.20.1", "1.20.1", Loader::Vanilla, None),
            ("fabric-loader-0.16.0-1.20.1", "1.20.1", Loader::Fabric, Some("0.16.0")),
            ("quilt-loader-0.27.1-1.21", "1.21", Loader::Quilt, Some("0.27.1")),
            ("1.20.1-forge-47.4.0", "1.20.1", Loader::Forge, Some("47.4.0")),
            ("1.8.9-forge1.8.9-11.15.1.2318-1.8.9", "1.8.9", Loader::Forge, Some("11.15.1.2318")),
            ("neoforge-21.1.269", "21.1.269", Loader::NeoForge, Some("21.1.269")),
            ("1.20.1-OptiFine_HD_U_I6", "1.20.1", Loader::OptiFine, None),
        ] {
            assert_eq!(describe(profile), (minecraft.to_string(), loader), "{profile}");
            assert_eq!(edition(profile, minecraft).as_deref(), edited, "{profile}");
        }
        assert_eq!(friendly("Kosh-Meu-Pacote-1.20.1"), "Meu Pacote");
    }

    #[test]
    fn reads_the_list_of_the_older_launcher() {
        let text = r#"[{"Id":"A","Name":"Última versão","Profile":"26.4.1","Minecraft":"26.4.1","Loader":"Vanilla","Channel":"release","FollowsLatest":true,"Created":"2026-12-27T12:00:00.1234567-03:00","LastPlayed":null,"SecondsPlayed":61,"MaximumRamMb":null,"JvmArguments":null}]"#;
        let items: Vec<Installation> = serde_json::from_str(text).unwrap();
        assert!(items[0].follows_latest && moment(&items[0].created).is_some());
        assert_eq!(items[0].time_played_text(), "1 min de jogo");
    }

    #[test]
    fn ids_never_leave_the_folder() {
        assert!(is_safe_id("Meu-pacote") && !is_safe_id("..") && !is_safe_id("a/b") && !is_safe_id("a\\b") && !is_safe_id("C:"));
        assert_eq!(new_id(&[], "  Olá, mundo!  "), "Ol-mundo");
        assert_eq!(new_id(&[], "ção"), "o");
        assert_eq!(new_id(&[], "!!!"), "instalacao");
    }
}
