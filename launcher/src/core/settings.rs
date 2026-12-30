//! What the player chose in Ajustes. The file is the same one the launcher used before it was in Rust.

use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use super::{lock, paths};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Settings {
    pub nickname: String,
    /// The chosen Microsoft account, or nothing for the offline nickname.
    pub account_id: Option<String>,
    pub installation_id: Option<String>,
    pub maximum_ram_mb: i32,
    pub jvm_arguments: String,
    pub screen_width: i32,
    pub screen_height: i32,
    pub full_screen: bool,
    /// 0 minimizes the launcher, 1 keeps it open, 2 hides it until the game closes.
    pub while_playing: i32,
    pub discord_presence: bool,
    /// The scene moves unless the player turned it off here.
    pub animate_scene: Option<bool>,
    /// The drawing that opens the launcher.
    pub opening_animation: bool,
    pub legacy_import_answered: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            nickname: "LuxPlayer".into(),
            account_id: None,
            installation_id: None,
            maximum_ram_mb: suggested_ram(),
            jvm_arguments: String::new(),
            screen_width: 1280,
            screen_height: 720,
            full_screen: false,
            while_playing: 0,
            discord_presence: true,
            animate_scene: None,
            opening_animation: true,
            legacy_import_answered: false,
        }
    }
}

impl Settings {
    pub fn animates(&self) -> bool {
        self.animate_scene.unwrap_or(true)
    }

    pub fn normalize(&mut self) {
        self.maximum_ram_mb = self.maximum_ram_mb.clamp(1024, total_ram().max(1024));
        self.screen_width = self.screen_width.clamp(640, 7680);
        self.screen_height = self.screen_height.clamp(360, 4320);
        self.while_playing = self.while_playing.clamp(0, 2);
    }
}

fn stored() -> &'static Mutex<Settings> {
    static SETTINGS: OnceLock<Mutex<Settings>> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        let path = paths::root().join("settings.json");
        let mut settings = match std::fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|_| {
                // Keep the unreadable file for the player and start from the defaults.
                let _ = std::fs::copy(&path, paths::with_suffix(&path, ".bak"));
                Settings::default()
            }),
            Err(_) => Settings::default(),
        };
        settings.normalize();
        Mutex::new(settings)
    })
}

pub fn get() -> Settings {
    lock(stored()).clone()
}

/// Changes the settings and saves them.
pub fn change(edit: impl FnOnce(&mut Settings)) {
    let mut settings = lock(stored());
    edit(&mut settings);
    settings.normalize();
    if let Ok(text) = serde_json::to_vec_pretty(&*settings) {
        let _ = paths::write_atomically(&paths::root().join("settings.json"), text);
    }
}

/// Memory of this PC, in MB.
pub fn total_ram() -> i32 {
    static TOTAL: OnceLock<i32> = OnceLock::new();
    *TOTAL.get_or_init(|| crate::system::total_memory_mb().unwrap_or(8192))
}

pub fn suggested_ram() -> i32 {
    ((total_ram() as f64 / 4096.0).round() as i32 * 1024).clamp(2048, 8192)
}

/// The rest of Windows needs memory too.
pub fn most_ram() -> i32 {
    ((total_ram() - 2048) / 512 * 512).max(2048)
}
