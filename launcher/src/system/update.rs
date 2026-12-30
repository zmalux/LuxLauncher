//! Keeps the installed launcher on the newest version published on GitHub. It downloads in the background
//! and changes the program when the launcher closes, or at once when the player asks.

use std::sync::{Mutex, OnceLock};

use velopack::sources::{AutoSource, GithubSource, UpdateSource};
use velopack::{UpdateCheck, UpdateInfo, UpdateManager, VelopackApp};

use crate::core::{REPOSITORY, lock};

/// Answers the installer and the updater first; in a normal start it returns at once.
pub fn answer_installer() {
    VelopackApp::build().run();
}

/// Nothing when the program was not installed by the installer, such as while developing, and also while the updater
/// still finishes the last change: so a miss is not remembered.
fn manager() -> Option<&'static UpdateManager> {
    static MANAGER: OnceLock<UpdateManager> = OnceLock::new();
    if MANAGER.get().is_none() {
        // LUXLAUNCHER_UPDATES points to a folder with packages, to try an update before publishing it.
        let source: Box<dyn UpdateSource> = match std::env::var("LUXLAUNCHER_UPDATES") {
            Ok(folder) if !folder.is_empty() => Box::new(AutoSource::new(&folder)),
            _ => Box::new(GithubSource::new(REPOSITORY, None, false)),
        };
        let _ = MANAGER.set(UpdateManager::new_boxed(source, None, None).ok()?);
    }
    MANAGER.get()
}

static READY: Mutex<Option<UpdateInfo>> = Mutex::new(None);

pub fn is_installed() -> bool {
    manager().is_some()
}

/// Downloads a newer version. Returns its number when it came now. It fails without internet, and while the updater
/// still finishes the last change.
pub fn download() -> Result<Option<String>, velopack::Error> {
    let Some(manager) = manager() else { return Ok(None) };
    let UpdateCheck::UpdateAvailable(found) = manager.check_for_updates()? else { return Ok(None) };
    let version = found.TargetFullRelease.Version.clone();
    if lock(&READY).as_ref().is_some_and(|x| x.TargetFullRelease.Version == version) {
        return Ok(None);
    }
    manager.download_updates(&found, None)?;
    *lock(&READY) = Some(*found);
    Ok(Some(version))
}

/// Changes the program as soon as this one ends.
pub fn apply_when_closed(reopen: bool) {
    if let (Some(manager), Some(ready)) = (manager(), lock(&READY).take()) {
        // When it fails, the next start tries again.
        let _ = manager.wait_exit_then_apply_updates(&ready.TargetFullRelease, !reopen, reopen, Vec::<String>::new());
    }
}
