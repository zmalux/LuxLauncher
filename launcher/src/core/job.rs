//! Errors, progress and cancelling, shared by everything that takes a while.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Cancelled,
    /// The server could not be reached.
    Offline,
    /// The server answered with this code.
    Status(u16),
    Other,
}

/// What went wrong, in words for the player.
#[derive(Clone, Debug)]
pub struct Error {
    pub kind: Kind,
    pub text: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn cancelled() -> Self {
        Self { kind: Kind::Cancelled, text: "Tarefa cancelada.".into() }
    }

    pub fn is_offline(&self) -> bool {
        self.kind == Kind::Offline
    }

    pub fn before(mut self, words: &str) -> Self {
        self.text = format!("{words} {}", self.text);
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

impl From<&str> for Error {
    fn from(text: &str) -> Self {
        Self { kind: Kind::Other, text: text.into() }
    }
}

impl From<String> for Error {
    fn from(text: String) -> Self {
        Self { kind: Kind::Other, text }
    }
}

impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        if error.kind() == std::io::ErrorKind::PermissionDenied {
            return format!("O Windows não deixou gravar em um arquivo. Feche o jogo e tente de novo. ({error})").into();
        }
        error.to_string().into()
    }
}

impl From<serde_json::Error> for Error {
    fn from(error: serde_json::Error) -> Self {
        format!("Um arquivo veio em um formato inesperado. ({error})").into()
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(error: zip::result::ZipError) -> Self {
        format!("O arquivo compactado não pôde ser aberto. ({error})").into()
    }
}

type Report = dyn Fn(&str, Option<f32>) + Send + Sync;

/// One long task: says how far it is and learns when the player gives up.
#[derive(Clone)]
pub struct Job {
    cancel: Arc<AtomicBool>,
    report: Arc<Report>,
}

impl Job {
    pub fn new(report: impl Fn(&str, Option<f32>) + Send + Sync + 'static) -> Self {
        Self { cancel: Arc::default(), report: Arc::new(report) }
    }

    /// A task nobody watches.
    pub fn quiet() -> Self {
        Self::new(|_, _| {})
    }

    pub fn say(&self, text: &str) {
        (self.report)(text, None);
    }

    /// `part` goes from 0 to 1.
    pub fn show(&self, text: &str, part: f64) {
        (self.report)(text, Some(part.clamp(0.0, 1.0) as f32));
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() { Err(Error::cancelled()) } else { Ok(()) }
    }
}
