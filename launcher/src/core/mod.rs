//! Everything the launcher does without a window. Nothing here knows about the screen.

pub mod account;
pub mod catalog;
pub mod content;
pub mod discord;
pub mod files;
pub mod game;
pub mod http;
pub mod installation;
pub mod job;
pub mod legacy;
pub mod loaders;
pub mod modpack;
pub mod notes;
pub mod optifine;
pub mod paths;
pub mod rust_game;
pub mod settings;
pub mod skin;
pub mod versions;

pub const NAME: &str = "LuxLauncher";
/// The number in Cargo.toml, which also makes GitHub publish a new version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPOSITORY: &str = "https://github.com/zmalux/LuxLauncher";

/// A lock that a thread that failed does not keep from the others.
pub fn lock<T>(value: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
