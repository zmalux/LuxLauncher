//! What the launcher asks from Windows. The other systems only have what the tests and the screens need.

#[cfg(windows)]
pub mod sign_in;
#[cfg(windows)]
pub mod update;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

#[cfg(not(windows))]
mod other;
#[cfg(not(windows))]
pub use other::*;

/// Now as a file name: 20261229-224503.
pub fn moment() -> String {
    let now = time::OffsetDateTime::now_utc().to_offset(crate::core::installation::offset());
    format!("{}{:02}{:02}-{:02}{:02}{:02}", now.year(), now.month() as u8, now.day(), now.hour(), now.minute(), now.second())
}

/// The kinds of file a dialog shows: what they are and how their names end.
pub type Kinds<'a> = (&'a str, &'a [&'a str]);
