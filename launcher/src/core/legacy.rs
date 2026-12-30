//! Brings worlds, mods and accounts from KoshLauncher. It only copies: the old folder stays as it was.

use std::fs;

use super::job::{Job, Result};
use super::{account, installation, paths};

pub fn is_available() -> bool {
    let old = paths::legacy();
    old.join("Minecraft/versions").is_dir() || old.join("Instances").is_dir()
}

/// Returns how many installations came.
pub fn import(job: &Job) -> Result<usize> {
    let old = paths::legacy();
    let mut files: Vec<_> = ["Minecraft", "Instances"].iter().flat_map(|x| paths::walk(&old.join(x))).collect();
    files.extend(Some(old.join("accounts.protected")).filter(|x| x.is_file()));
    for (index, file) in files.iter().enumerate() {
        job.check()?;
        let target = paths::root().join(file.strip_prefix(&old).unwrap_or(file));
        if !target.exists() {
            paths::parent(&target)?;
            let temporary = paths::with_suffix(&target, ".import");
            fs::copy(file, &temporary)?;
            fs::rename(&temporary, &target)?;
        }
        if index % 20 == 0 {
            job.show("Copiando seus dados do KoshLauncher...", index as f64 / files.len() as f64);
        }
    }
    account::reload();
    let mut adopted = 0;
    for folder in paths::list(&paths::versions()) {
        let profile = paths::name_of(&folder);
        // Only profiles that were played have an instance folder with the player's things.
        if paths::version_file(&profile, "json").is_file() && old.join("Instances").join(&profile).is_dir() && installation::adopt(&profile, &profile)? {
            adopted += 1;
        }
    }
    Ok(adopted)
}
