//! Loads pictures away from the window, already at the size they are shown, so none of them takes more memory than it needs.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Condvar, Mutex, Once};
use std::time::{Duration, SystemTime};

use image::DynamicImage;
use image::imageops::FilterType;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer};

use crate::core::{http, lock, paths};

pub type Pixels = SharedPixelBuffer<Rgba8Pixel>;

#[derive(Clone, Debug)]
pub enum From {
    Web(String),
    File(PathBuf),
}

/// How a picture gets to its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fit {
    /// Fills the size and loses the edges.
    Cover,
    /// Fits in the size and keeps its shape.
    Inside,
}

struct Task {
    from: From,
    size: (u32, u32),
    fit: Fit,
    then: Box<dyn FnOnce(Pixels) + Send>,
}

static TASKS: Mutex<VecDeque<Task>> = Mutex::new(VecDeque::new());
static WAKE: Condvar = Condvar::new();
/// How many pixels of the screen are in one of the window's, times 100.
static SCALE: AtomicU32 = AtomicU32::new(100);

pub fn set_scale(scale: f32) {
    SCALE.store((scale * 100.0) as u32, Ordering::Relaxed);
}

/// `size` is in the window's pixels. `then` runs on the thread that loaded; a picture that can't be read never arrives.
pub fn load(from: From, size: (u32, u32), fit: Fit, then: impl FnOnce(Pixels) + Send + 'static) {
    static START: Once = Once::new();
    START.call_once(|| {
        for _ in 0..4 {
            super::work(|| {
                loop {
                    let mut tasks = lock(&TASKS);
                    let task = loop {
                        match tasks.pop_front() {
                            Some(task) => break task,
                            None => tasks = WAKE.wait(tasks).unwrap_or_else(|x| x.into_inner()),
                        }
                    };
                    drop(tasks);
                    if let Some(pixels) = read(&task.from, task.size, task.fit) {
                        (task.then)(pixels);
                    }
                }
            });
        }
    });
    lock(&TASKS).push_back(Task { from, size, fit, then: Box::new(then) });
    WAKE.notify_one();
}

/// Loads a picture for the screen, and puts it there if the window is still open.
pub fn show(from: From, size: (u32, u32), fit: Fit, then: impl FnOnce(&crate::Main, Image) + Send + 'static) {
    load(from, size, fit, move |pixels| super::on_screen(move |window| then(window, Image::from_rgba8(pixels))));
}

fn read(from: &From, size: (u32, u32), fit: Fit) -> Option<Pixels> {
    let scale = SCALE.load(Ordering::Relaxed);
    let size = (size.0 * scale / 100, size.1 * scale / 100);
    match from {
        From::File(path) => Some(pixels(&resize(image::load_from_memory(&std::fs::read(path).ok()?).ok()?, size, fit))),
        From::Web(url) => {
            if !url.starts_with("https://") {
                return None;
            }
            // Kept already small, so the next start shows it at once.
            let name = http::hex(&<sha1::Sha1 as sha1::Digest>::digest(format!("{url} {size:?} {fit:?}")));
            let kept = folder().join(name);
            if let Some(known) = std::fs::read(&kept).ok().and_then(|x| image::load_from_memory(&x).ok()) {
                return Some(pixels(&known));
            }
            let picture = resize(image::load_from_memory(&http::bytes(url).ok()?).ok()?, size, fit);
            let mut data = std::io::Cursor::new(Vec::new());
            let done = if picture.color().has_alpha() {
                picture.write_to(&mut data, image::ImageFormat::Png)
            } else {
                picture.to_rgb8().write_with_encoder(image::codecs::jpeg::JpegEncoder::new_with_quality(&mut data, 88))
            };
            if done.is_ok() {
                let _ = paths::write_atomically(&kept, data.into_inner());
            }
            Some(pixels(&picture))
        }
    }
}

fn resize(picture: DynamicImage, (width, height): (u32, u32), fit: Fit) -> DynamicImage {
    if picture.width() <= width && picture.height() <= height {
        return picture;
    }
    match fit {
        Fit::Cover => picture.resize_to_fill(width.min(picture.width()), height.min(picture.height()), FilterType::Triangle),
        Fit::Inside => picture.resize(width, height, FilterType::Triangle),
    }
}

pub fn pixels(picture: &DynamicImage) -> Pixels {
    let picture = picture.to_rgba8();
    Pixels::clone_from_slice(picture.as_raw(), picture.width(), picture.height())
}

fn folder() -> PathBuf {
    paths::cache().join("pictures")
}

/// Drops the web pictures that nobody saw in the last month.
pub fn clean() {
    for file in paths::list(&folder()) {
        let old = file.metadata().and_then(|x| x.modified()).is_ok_and(|x| SystemTime::now().duration_since(x).is_ok_and(|x| x > Duration::from_secs(30 * 86400)));
        if old {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// The path when there is a file in it.
pub fn file(path: &Path) -> Option<From> {
    path.is_file().then(|| From::File(path.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_get_the_size_they_are_shown_at() {
        let picture = DynamicImage::new_rgb8(1920, 1080);
        let size = |fit| {
            let made = resize(picture.clone(), (290, 128), fit);
            (made.width(), made.height())
        };
        assert_eq!(size(Fit::Cover), (290, 128));
        assert_eq!(size(Fit::Inside), (228, 128));
        assert_eq!(resize(DynamicImage::new_rgb8(16, 16), (56, 56), Fit::Cover).width(), 16);
    }
}
