//! What changed in each version of the game, read inside the launcher.

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use slint::{ComponentHandle, StyledText};

use super::pictures::{self, Fit, From};
use super::{edit, new, on_screen, rows, shell, work};
use crate::core::notes::{self, Block, Note};
use crate::{BlockKind, Main, NoteBlock, NoteCard, Notes, Page, launcher};

thread_local! {
    static ALL: RefCell<Arc<Vec<Note>>> = RefCell::default();
    /// Counts what the player opened, so a slow answer doesn't replace a newer one.
    static TURN: Cell<u32> = const { Cell::new(0) };
}

pub fn begin(window: &Main) {
    let notes = window.global::<Notes>();
    notes.on_open(|index| {
        if let Some(window) = super::window() {
            open(&window, index as usize);
        }
    });
    notes.on_filtered(|| {
        if let Some(window) = super::window() {
            fill(&window);
        }
    });
    notes.on_open_page(|| {
        if let Some(note) = current() {
            launcher::open(notes::page(&note));
        }
    });
    notes.on_play_version(|| {
        if let Some(note) = current() {
            new::open(new::Purpose::Version(note.version));
        }
    });
}

fn current() -> Option<Note> {
    let index = super::window()?.global::<Notes>().get_current().index;
    ALL.with_borrow(|x| x.get(index as usize).cloned())
}

/// The news of the first page. Without internet the page works without them.
pub fn load() {
    let Ok(all) = notes::list() else { return };
    on_screen(move |window| {
        ALL.set(all.clone());
        let newest: Vec<(usize, &Note)> = all.iter().enumerate().filter(|x| x.1.release).take(4).collect();
        window.global::<Notes>().set_cards(rows(newest.iter().map(|x| card(x.0, x.1))));
        for (index, note) in newest {
            let Some(url) = note.picture.clone() else { continue };
            pictures::show(From::Web(url), (300, 128), Fit::Cover, move |window, picture| {
                edit(&window.global::<Notes>().get_cards(), |x| x.index == index as i32, |x| (x.picture, x.has_picture) = (picture.clone(), true));
            });
        }
    });
}

fn card(index: usize, note: &Note) -> NoteCard {
    NoteCard { index: index as i32, title: note.title.as_str().into(), version: note.version.as_str().into(), date: note.date.as_str().into(), release: note.release, ..Default::default() }
}

fn fill(window: &Main) {
    let notes = window.global::<Notes>();
    let (filter, snapshots) = (notes.get_filter().trim().to_lowercase(), notes.get_snapshots());
    let list = ALL.with_borrow(|all| {
        let found = all.iter().enumerate().filter(|(_, x)| (snapshots || x.release) && (x.version.to_lowercase().contains(&filter) || x.title.to_lowercase().contains(&filter)));
        found.map(|(index, x)| card(index, x)).collect::<Vec<_>>()
    });
    notes.set_list(rows(list));
}

fn open(window: &Main, index: usize) {
    let Some(note) = ALL.with_borrow(|x| x.get(index).cloned()) else { return };
    let notes = window.global::<Notes>();
    let turn = TURN.get() + 1;
    TURN.set(turn);
    notes.set_current(card(index, &note));
    notes.set_blocks(rows([]));
    notes.set_status("Carregando as notas...".into());
    if window.global::<crate::Shell>().get_page() != Page::Notes {
        notes.set_filter("".into());
        notes.set_snapshots(!note.release);
        fill(window);
        shell::go(window, Page::Notes);
    }
    work(move || {
        let read = notes::read(&note);
        on_screen(move |window| {
            if TURN.get() != turn {
                return;
            }
            let notes = window.global::<Notes>();
            match read {
                Ok(blocks) => {
                    notes.set_status("".into());
                    notes.set_scroll(0.0);
                    show(window, note.picture, blocks, turn);
                }
                Err(error) => notes.set_status(format!("As notas não carregaram. {}", error.text).into()),
            }
        });
    });
}

/// `cover` is the picture of the version, over its notes.
fn show(window: &Main, cover: Option<String>, blocks: Vec<Block>, turn: u32) {
    let covers = usize::from(cover.is_some());
    let mut pictures = Vec::new();
    let made = cover.map(Block::Picture).into_iter().chain(blocks).enumerate().map(|(index, block)| {
        let (kind, level, text) = match block {
            Block::Heading { level, text } => (
                match level {
                    ..=1 => BlockKind::BigHeading,
                    2 => BlockKind::Heading,
                    _ => BlockKind::SmallHeading,
                },
                0,
                text,
            ),
            Block::Text(text) => (BlockKind::Text, 0, text),
            Block::Item { level, text } => (BlockKind::Item, i32::from(level), text),
            Block::Picture(url) => {
                pictures.push((index, url));
                (BlockKind::Picture, 0, String::new())
            }
        };
        let text = if matches!(kind, BlockKind::BigHeading | BlockKind::Heading | BlockKind::SmallHeading) { format!("**{text}**") } else { text };
        NoteBlock { kind, level, text: StyledText::from_markdown(&text).unwrap_or_else(|_| StyledText::from_plain_text(&text)), ..Default::default() }
    });
    window.global::<Notes>().set_blocks(rows(made.collect::<Vec<_>>()));
    for (index, url) in pictures {
        let (height, fit) = if index < covers { (240, Fit::Cover) } else { (420, Fit::Inside) };
        pictures::show(From::Web(url), (860, height), fit, move |window, picture| {
            use slint::Model;
            let blocks = window.global::<Notes>().get_blocks();
            if TURN.get() == turn
                && let Some(mut row) = blocks.row_data(index)
            {
                (row.picture, row.has_picture) = (picture, true);
                blocks.set_row_data(index, row);
            }
        });
    }
}
