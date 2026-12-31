//! Joins the screens to what the launcher does. The window lives on one thread; everything slow happens on others.

pub mod accounts;
pub mod explore;
pub mod export;
pub mod home;
pub mod installs;
pub mod manage;
pub mod new;
pub mod notes;
pub mod pictures;
pub mod settings;
pub mod shell;
pub mod skin;

use std::rc::Rc;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::{ComponentHandle, Model, ModelRc, VecModel};

use crate::Main;

static WINDOW: OnceLock<slint::Weak<Main>> = OnceLock::new();

pub fn begin(window: &Main) {
    let _ = WINDOW.set(window.as_weak());
    accounts::begin(window);
    explore::begin(window);
    export::begin(window);
    home::begin(window);
    installs::begin(window);
    manage::begin(window);
    new::begin(window);
    notes::begin(window);
    settings::begin(window);
    shell::begin(window);
    skin::begin(window);
}

/// The window, for code that already runs on its thread.
pub fn window() -> Option<Main> {
    WINDOW.get()?.upgrade()
}

/// Runs on the window's thread, as soon as it is free. Without a window, never.
pub fn on_screen(then: impl FnOnce(&Main) + Send + 'static) {
    if let Some(window) = WINDOW.get() {
        let _ = window.upgrade_in_event_loop(move |x| then(&x));
    }
}

/// Runs away from the window's thread.
pub fn work(task: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().stack_size(1 << 20).spawn(task);
}

/// Shows again everything that depends on the player's data. Many changes in a row become one.
pub fn changed() {
    static WAITING: AtomicBool = AtomicBool::new(false);
    if WAITING.swap(true, Ordering::AcqRel) {
        return;
    }
    if WINDOW.get().is_none() {
        WAITING.store(false, Ordering::Release);
        return;
    }
    on_screen(|window| {
        WAITING.store(false, Ordering::Release);
        shell::refresh(window);
        accounts::refresh(window);
        installs::refresh(window);
        manage::refresh(window);
        explore::refresh(window);
        skin::refresh(window);
        settings::refresh(window);
    });
}

/// Rows for a list.
pub fn rows<T: Clone + 'static>(items: impl IntoIterator<Item = T>) -> ModelRc<T> {
    ModelRc::from(Rc::new(items.into_iter().collect::<VecModel<T>>()))
}

pub fn names<'a>(items: impl IntoIterator<Item = &'a str>) -> ModelRc<slint::SharedString> {
    rows(items.into_iter().map(Into::into))
}

/// Changes the rows that match.
pub fn edit<T: Clone + 'static>(rows: &ModelRc<T>, matches: impl Fn(&T) -> bool, change: impl Fn(&mut T)) {
    for index in 0..rows.row_count() {
        if let Some(mut row) = rows.row_data(index)
            && matches(&row)
        {
            change(&mut row);
            rows.set_row_data(index, row);
        }
    }
}

/// Asks for files away from the window, one dialog at a time.
pub fn pick(ask: impl FnOnce() + Send + 'static) {
    static OPEN: AtomicBool = AtomicBool::new(false);
    if !OPEN.swap(true, Ordering::AcqRel) {
        work(|| {
            ask();
            OPEN.store(false, Ordering::Release);
        });
    }
}

pub fn gigabytes(megabytes: i32) -> String {
    format!("{:.1} GB", megabytes as f32 / 1024.0).replace(".0", "").replace('.', ",")
}
