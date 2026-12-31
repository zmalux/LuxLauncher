//! The first page moves: the garden behind it, and the drawing that opens the launcher.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use slint::{ComponentHandle, Image, Timer, TimerMode};

use crate::art::opening::{self, Opening as Drawing};
use crate::art::scene::{self, Scene as Garden};
use crate::core::settings;
use crate::{Main, Opening, Page, Scene, Shell, launcher};

thread_local! {
    static GARDEN: RefCell<Option<Garden>> = const { RefCell::new(None) };
    static SIZE: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    /// How long the garden has been moving. It stops where it was when nobody sees it.
    static MOMENT: Cell<f32> = const { Cell::new(0.0) };
    static MOVES: Timer = Timer::default();
    static OPENS: Timer = Timer::default();
}

const FRAME: Duration = Duration::from_millis(66);
/// The garden counts time in steps of 90 milliseconds.
const STEP: f32 = 66.0 / 90.0;

pub fn begin(window: &Main) {
    let weak = window.as_weak();
    window.global::<Scene>().on_resized(move |width, height| {
        SIZE.set(((width / scene::PIXEL).ceil() as i32, (height / scene::PIXEL).ceil() as i32));
        // The size changes many times while the player drags the edge; the garden is made again once per frame.
        if let Some(window) = weak.upgrade()
            && !MOVES.with(Timer::running)
        {
            paint(&window);
        }
    });
}

fn paint(window: &Main) {
    let size = SIZE.get();
    if size.0 < 8 || size.1 < 8 {
        return;
    }
    GARDEN.with_borrow_mut(|garden| {
        if garden.as_ref().is_none_or(|x| x.size() != size) {
            *garden = Some(Garden::new(size.0, size.1));
        }
        if let Some(garden) = garden {
            window.global::<Scene>().set_frame(Image::from_rgb8(garden.paint(MOMENT.get())));
        }
    });
}

/// The garden only moves while somebody can see it.
pub fn follow_page(window: &Main) {
    let seen = window.global::<Shell>().get_page() == Page::Home && window.window().is_visible() && launcher::running().is_none();
    if !seen || !settings::get().animates() {
        MOVES.with(Timer::stop);
        if window.global::<Shell>().get_page() != Page::Home {
            GARDEN.set(None);
        }
        return;
    }
    if MOVES.with(Timer::running) {
        return;
    }
    let weak = window.as_weak();
    MOVES.with(|x| {
        x.start(TimerMode::Repeated, FRAME, move || {
            let Some(window) = weak.upgrade() else { return };
            if !window.window().is_minimized() && !window.global::<Opening>().get_covers() {
                MOMENT.set(MOMENT.get() + STEP);
                paint(&window);
            }
        })
    });
}

/// Draws the kitten and the name, then opens the launcher. `then` runs when it is over.
pub fn open(window: &Main, then: impl Fn() + 'static) {
    if !settings::get().opening_animation {
        then();
        return;
    }
    let cat = image::load_from_memory(include_bytes!("../../assets/cat.png")).map(|x| x.to_rgba8()).unwrap_or_default();
    let size = window.window().size().to_logical(window.window().scale_factor());
    let size = if size.width < 8.0 { slint::LogicalSize::new(1200.0, 780.0) } else { size };
    let mut drawing = Drawing::new((size.width / opening::PIXEL).ceil() as i32, (size.height / opening::PIXEL).ceil() as i32, &cat);
    let screen = window.global::<Opening>();
    screen.set_frame(Image::from_rgba8(drawing.paint(0.0)));
    screen.set_covers(true);
    screen.set_shown(true);

    // Time starts with the first frame on the screen, not while Windows is still making the window.
    let time = Rc::new(Cell::new(None::<(Instant, f32)>));
    let skipped = time.clone();
    screen.on_skip(move || {
        if let Some((start, before)) = skipped.get() {
            let now = before + start.elapsed().as_secs_f32();
            skipped.set(Some((Instant::now(), now.max(opening::DISSOLVE))));
        }
    });
    let weak = window.as_weak();
    OPENS.with(|x| {
        x.start(TimerMode::Repeated, Duration::from_millis(25), move || {
            let Some(window) = weak.upgrade() else { return };
            let (start, before) = time.get().unwrap_or((Instant::now(), 0.0));
            time.set(Some((start, before)));
            let now = before + start.elapsed().as_secs_f32();
            let screen = window.global::<Opening>();
            screen.set_covers(now < opening::DISSOLVE);
            if now < opening::END {
                screen.set_frame(Image::from_rgba8(drawing.paint(now)));
                return;
            }
            OPENS.with(Timer::stop);
            screen.set_shown(false);
            screen.set_frame(Image::default());
            then();
        })
    });
}
