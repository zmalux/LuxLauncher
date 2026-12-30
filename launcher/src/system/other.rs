//! Enough to build, test and draw the launcher away from Windows. Nobody plays with it.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::Kinds;
use crate::core::job::Result;

pub fn total_memory_mb() -> Option<i32> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    text.lines().next()?.split_whitespace().nth(1)?.parse::<i64>().ok().map(|x| (x / 1024) as i32)
}

pub fn protect(clear: &[u8]) -> Option<Vec<u8>> {
    Some(clear.to_vec())
}

pub fn unprotect(hidden: &[u8]) -> Option<Vec<u8>> {
    Some(hidden.to_vec())
}

pub fn hide_window(_: &mut Command) {}

pub fn recycle(path: &Path) -> Result<()> {
    crate::core::paths::delete_quietly(path);
    Ok(())
}

pub fn open(path: &str) -> bool {
    Command::new("xdg-open").arg(path).spawn().is_ok()
}

pub fn pick_files(_: &str, _: Kinds, _: bool) -> Vec<PathBuf> {
    Vec::new()
}

pub fn pick_target(_: &str, _: Kinds, _: &str) -> Option<PathBuf> {
    None
}

pub fn copy(_: &str) -> bool {
    true
}

pub fn complain(text: &str) {
    eprintln!("{text}");
}

pub fn is_first(_: &str, _: impl Fn() + Send + 'static) -> bool {
    true
}
