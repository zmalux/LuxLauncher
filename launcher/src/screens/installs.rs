//! The installations, in the lists of the first two pages.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::SystemTime;

use slint::{ComponentHandle, Image};

use super::pictures::{self, Fit, From};
use super::{changed, manage, names, new, on_screen, pick, rows, shell};
use crate::core::installation::{self, Installation, Loader};
use crate::core::modpack;
use crate::{Installs, Item, Main, launcher, system};

thread_local! {
    /// The pictures of the installations, and when each file changed.
    static PICTURES: RefCell<HashMap<PathBuf, (SystemTime, Option<Image>)>> = RefCell::default();
}

pub fn begin(window: &Main) {
    let installs = window.global::<Installs>();
    installs.on_play(|id| launcher::play(&id));
    installs.on_select(|id| {
        if !launcher::is_busy() && launcher::running().is_none() {
            launcher::select(&id);
        }
    });
    installs.on_select_at(|index| {
        if let Some(item) = installation::all().get(index as usize) {
            launcher::select(&item.id);
        }
    });
    installs.on_manage(|id| manage::open(&id));
    installs.on_folder(|id| {
        if let Some(item) = installation::find(&id) {
            launcher::open_folder(&item.folder());
        }
    });
    installs.on_create(|| new::open(new::Purpose::Installation));
    installs.on_create_modpack(|| new::open(new::Purpose::Modpack));
    installs.on_import(|| {
        pick(|| {
            if let Some(file) = system::pick_files("Importar modpack", ("Modpacks (*.mrpack, *.zip)", &["mrpack", "zip"]), false).pop() {
                import(file);
            }
        });
    });
}

pub fn import(file: PathBuf) {
    launcher::run(move |job| {
        let item = modpack::install_file(&file, None, job)?;
        launcher::select(&item.id);
        shell::notify(&format!("{} está pronto para jogar.", item.name));
        Ok(None)
    });
}

pub fn refresh(window: &Main) {
    let all = installation::all();
    let selected = launcher::selected();
    let at = all.iter().position(|x| Some(&x.id) == selected.as_ref().map(|x| &x.id));
    let items: Vec<Item> = all.iter().map(row).collect();
    let installs = window.global::<Installs>();
    installs.set_names(names(all.iter().map(|x| x.name.as_str())));
    installs.set_recent(rows(items.iter().take(4).cloned()));
    installs.set_selected(at.map(|x| items[x].clone()).unwrap_or_default());
    installs.set_selected_index(at.map_or(-1, |x| x as i32));
    installs.set_items(rows(items));
}

pub fn row(item: &Installation) -> Item {
    let picture = picture(item);
    let tint = match item.loader {
        Loader::Vanilla => 0x9BE08C,
        Loader::Fabric => 0xF0DDB4,
        Loader::Quilt => 0xE08CF0,
        Loader::Forge => 0x8FB4F2,
        Loader::NeoForge => 0xFFB072,
        Loader::OptiFine => 0x7FE3E8,
        Loader::Rust => 0xFF9BD4,
    };
    Item {
        id: item.id.as_str().into(),
        name: item.name.as_str().into(),
        subtitle: item.subtitle().into(),
        last_played: item.last_played_text().into(),
        info: item.info().into(),
        has_picture: picture.is_some(),
        picture: picture.unwrap_or_default(),
        icon: if item.is_rust() { "rust" } else { "cube" }.into(),
        tint: slint::Color::from_argb_encoded(0xFF00_0000 | tint),
        fixed: item.is_fixed(),
    }
}

/// The picture the player chose. The first time it comes a moment later, with another refresh.
fn picture(item: &Installation) -> Option<Image> {
    let path = item.picture();
    let when = path.metadata().and_then(|x| x.modified()).ok()?;
    PICTURES.with_borrow_mut(|known| match known.get(&path) {
        Some((time, picture)) if *time == when => picture.clone(),
        _ => {
            known.insert(path.clone(), (when, None));
            pictures::load(From::File(path.clone()), (64, 64), Fit::Cover, move |pixels| {
                on_screen(move |_| {
                    PICTURES.with_borrow_mut(|x| x.insert(path, (when, Some(Image::from_rgba8(pixels)))));
                    changed();
                });
            });
            None
        }
    })
}
