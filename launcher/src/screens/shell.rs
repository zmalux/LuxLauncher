//! The window around the pages: its buttons, the notices, the bar of the task that runs, and how the launcher closes.

use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use slint::winit_030::{WinitWindowAccessor, winit};
use slint::{CloseRequestResponse, ComponentHandle, Timer, TimerMode};

use super::{home, manage, on_screen};
use crate::core::lock;
use crate::{Confirm, Dialog, Main, Page, Shell, core, launcher};

type Action = Box<dyn Fn() + Send>;

thread_local! {
    static NOTICE: Timer = Timer::default();
    static ACTION: RefCell<Option<Action>> = const { RefCell::new(None) };
    static ACCEPT: RefCell<Option<Box<dyn FnOnce()>>> = const { RefCell::new(None) };
    static CLOSES_AFTER_GAME: Cell<bool> = const { Cell::new(false) };
    static REOPEN: Cell<bool> = const { Cell::new(false) };
}

pub fn begin(window: &Main) {
    let shell = window.global::<Shell>();
    shell.on_go(|page| with(|window| go(window, page)));
    shell.on_minimize(|| with(|window| window.window().set_minimized(true)));
    shell.on_maximize(|| with(|window| window.window().set_maximized(!window.window().is_maximized())));
    shell.on_close(|| with(close));
    shell.on_cancel_job(launcher::cancel);
    shell.on_notice_closed(|| with(hide_notice));
    shell.on_notice_clicked(|| {
        with(hide_notice);
        if let Some(action) = ACTION.take() {
            action();
        }
    });
    shell.on_close_dialog(|| with(close_dialog));
    shell.on_open_link(|address| {
        if address.starts_with("https://") || address.starts_with("http://") {
            launcher::open(address.as_str());
        }
    });
    window.global::<Confirm>().on_accept(|| {
        with(close_dialog);
        if let Some(action) = ACCEPT.take() {
            action();
        }
    });
    window.window().on_close_requested(|| {
        with(close);
        CloseRequestResponse::KeepWindowShown
    });
    window.window().on_winit_window_event(|_, event| {
        match event {
            winit::event::WindowEvent::DroppedFile(path) => manage::dropped(path.clone()),
            winit::event::WindowEvent::Resized(_) | winit::event::WindowEvent::ScaleFactorChanged { .. } => with(|window| {
                window.global::<Shell>().set_maximized(window.window().is_maximized());
                super::pictures::set_scale(window.window().scale_factor());
            }),
            _ => {}
        }
        slint::winit_030::EventResult::Propagate
    });
}

fn with(then: impl FnOnce(&Main)) {
    if let Some(window) = super::window() {
        then(&window);
    }
}

pub fn go(window: &Main, page: Page) {
    window.global::<Shell>().set_page(page);
    home::follow_page(window);
    match page {
        Page::Explore => super::explore::entered(window),
        Page::Skin => super::skin::refresh(window),
        Page::Settings => super::settings::fill(window),
        Page::Installation => manage::entered(window),
        _ => {}
    }
}

pub fn open_dialog(window: &Main, dialog: Dialog) {
    window.global::<Shell>().set_dialog(dialog);
}

pub fn close_dialog(window: &Main) {
    let shell = window.global::<Shell>();
    if shell.get_dialog() == Dialog::Accounts {
        super::accounts::left();
    }
    shell.set_dialog(Dialog::None);
}

/// Asks before something that is hard to undo.
pub fn confirm(window: &Main, title: &str, text: &str, action: &str, accept: impl FnOnce() + 'static) {
    let confirm = window.global::<Confirm>();
    confirm.set_title(title.into());
    confirm.set_text(text.into());
    confirm.set_action(action.into());
    ACCEPT.set(Some(Box::new(accept)));
    open_dialog(window, Dialog::Confirm);
}

pub fn refresh(window: &Main) {
    let shell = window.global::<Shell>();
    shell.set_busy(launcher::is_busy());
    shell.set_playing(launcher::running().is_some());
    home::follow_page(window);
}

// Notices

pub fn notify(text: &str) {
    say(text, false, "", None);
}

pub fn fail(text: &str) {
    say(text, true, "", None);
}

/// A notice with a button.
pub fn offer(text: &str, error: bool, label: &str, action: impl Fn() + Send + 'static) {
    say(text, error, label, Some(Box::new(action)));
}

fn say(text: &str, error: bool, label: &str, action: Option<Action>) {
    let (text, label) = (text.to_string(), label.to_string());
    on_screen(move |window| {
        let shell = window.global::<Shell>();
        shell.set_notice(text.into());
        shell.set_notice_error(error);
        shell.set_notice_action(label.into());
        shell.set_notice_shown(true);
        let time = Duration::from_secs(if error || action.is_some() { 20 } else { 6 });
        ACTION.set(action);
        NOTICE.with(|x| x.start(TimerMode::SingleShot, time, || with(hide_notice)));
    });
}

fn hide_notice(window: &Main) {
    window.global::<Shell>().set_notice_shown(false);
    NOTICE.with(Timer::stop);
}

// The task

/// The bar shows only the newest news: a download brings more of them than the screen can draw.
pub fn report(text: &str, part: Option<f32>) {
    static NEWEST: Mutex<(String, Option<f32>)> = Mutex::new((String::new(), None));
    static WAITING: AtomicBool = AtomicBool::new(false);
    *lock(&NEWEST) = (text.into(), part);
    if !WAITING.swap(true, Ordering::AcqRel) {
        on_screen(|window| {
            WAITING.store(false, Ordering::Release);
            let (text, part) = lock(&NEWEST).clone();
            let shell = window.global::<Shell>();
            shell.set_job_text(text.into());
            shell.set_job_part(part.unwrap_or(-1.0));
        });
    }
}

// The game and the end

pub fn game_started() {
    on_screen(|window| match core::settings::get().while_playing {
        0 => window.window().set_minimized(true),
        2 => {
            let _ = window.hide();
        }
        _ => {}
    });
}

pub fn game_ended() {
    on_screen(|window| {
        if CLOSES_AFTER_GAME.get() {
            let _ = slint::quit_event_loop();
        } else if core::settings::get().while_playing != 1 {
            bring_back(window);
        }
    });
}

/// Another start of the launcher, or the end of a game, brings this window to the front.
pub fn bring_back(window: &Main) {
    CLOSES_AFTER_GAME.set(false);
    let _ = window.show();
    window.window().set_minimized(false);
    window.window().with_winit_window(|x| x.focus_window());
    home::follow_page(window);
}

fn close(window: &Main) {
    if launcher::running().is_some_and(|x| !x.is_rust()) {
        // The launcher keeps the game's log and play time, so it only leaves the screen until the game ends.
        CLOSES_AFTER_GAME.set(true);
        let _ = window.hide();
    } else if launcher::is_busy() {
        let text = format!("{} Se fechar agora, esta tarefa será cancelada.", window.global::<Shell>().get_job_text());
        confirm(window, "Cancelar e fechar?", &text, "Fechar o launcher", || {
            launcher::cancel();
            let _ = slint::quit_event_loop();
        });
    } else {
        let _ = window.hide();
        let _ = slint::quit_event_loop();
    }
}

/// Closes to open again in the new version.
pub fn restart() {
    on_screen(|window| {
        REOPEN.set(true);
        close(window);
    });
}

pub fn reopens() -> bool {
    REOPEN.get()
}
