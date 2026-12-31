//! Everything Mojang publishes, from rd-132211 to the newest snapshot. The last answer is kept for playing offline.

use std::sync::{Arc, Mutex};

use serde::Deserialize;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::job::Result;
use super::{http, installation, lock, paths};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct Version {
    pub id: String,
    #[serde(rename = "type")]
    pub channel: String,
    pub url: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(rename = "releaseTime")]
    pub released: String,
}

impl Version {
    pub fn date(&self) -> String {
        date_of(&self.released)
    }
}

/// A date of Mojang's as Brazil writes it.
pub fn date_of(text: &str) -> String {
    OffsetDateTime::parse(text, &Rfc3339).map(installation::date).unwrap_or_default()
}

#[derive(Debug, Deserialize)]
struct Latest {
    release: String,
}

#[derive(Debug, Deserialize)]
pub struct Manifest {
    latest: Latest,
    pub versions: Vec<Version>,
}

impl Manifest {
    pub fn latest(&self) -> &str {
        &self.latest.release
    }

    pub fn find(&self, id: &str) -> Option<&Version> {
        self.versions.iter().find(|x| x.id == id)
    }
}

pub fn get() -> Result<Arc<Manifest>> {
    static LOADED: Mutex<Option<Arc<Manifest>>> = Mutex::new(None);
    let mut loaded = lock(&LOADED);
    if let Some(manifest) = &*loaded {
        return Ok(manifest.clone());
    }
    let manifest: Manifest = serde_json::from_slice(&fetch("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json", "versions.json")?)?;
    Ok(loaded.insert(Arc::new(manifest)).clone())
}

/// The newest answer of a server, or the last one kept when there is no internet.
pub fn fetch(url: &str, name: &str) -> Result<Vec<u8>> {
    let cache = paths::cache().join(name);
    match http::bytes(url) {
        Ok(data) => {
            let _ = paths::write_atomically(&cache, &data);
            Ok(data)
        }
        Err(error) => std::fs::read(&cache).map_err(|_| error),
    }
}
