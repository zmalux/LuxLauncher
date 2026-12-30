//! Shows the player's skin and changes it.

use std::cell::RefCell;
use std::path::PathBuf;

use image::RgbaImage;
use slint::{ComponentHandle, Image};

use super::{names, on_screen, pick, shell, work};
use crate::core::installation::{self, Installation, Loader};
use crate::core::job::Result;
use crate::core::{account, paths, settings, skin};
use crate::{Main, Page, Shell, Skin, launcher, system};

#[derive(Default)]
struct State {
    /// The file the player chose. Until then the page shows the skin of the account.
    chosen: Option<Vec<u8>>,
    shown: Option<RgbaImage>,
    account: Option<String>,
    targets: Vec<Installation>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

pub fn begin(window: &Main) {
    let page = window.global::<Skin>();
    page.on_choose(|| {
        pick(|| {
            if let Some(file) = system::pick_files("Escolha sua skin", ("Skin (*.png)", &["png"]), false).pop() {
                on_screen(|_| load(file));
            }
        });
    });
    page.on_arms(|slim| {
        if let Some(window) = super::window() {
            window.global::<Skin>().set_slim(slim);
            draw(&window);
        }
    });
    page.on_apply(|| {
        let Some(window) = super::window() else { return };
        let page = window.global::<Skin>();
        STATE.with_borrow(|x| {
            if let Some(data) = &x.chosen {
                launcher::apply_skin(data.clone(), page.get_slim(), x.targets.get(page.get_target() as usize).cloned());
            }
        });
    });
}

pub fn refresh(window: &Main) {
    if window.global::<Shell>().get_page() != Page::Skin {
        return;
    }
    let page = window.global::<Skin>();
    let account = account::current();
    let targets: Vec<_> = installation::recent().into_iter().filter(|x| x.loader == Loader::Fabric).collect();
    page.set_title(account.as_ref().map_or("Skin offline".into(), |x| format!("Skin da conta {}", x.name)).into());
    page.set_text(if account.is_some() {
        "A skin é enviada para sua conta do Minecraft e aparece para todos.".into()
    } else if targets.is_empty() {
        "Sem conta Microsoft, a skin só aparece neste PC e precisa de uma instalação com Fabric. Crie uma ou entre na sua conta.".into()
    } else {
        format!("Aparece só neste PC, para o nick {}, usando o mod CustomSkinLoader.", settings::get().nickname).into()
    });
    page.set_asks_target(account.is_none() && !targets.is_empty());
    page.set_targets(names(targets.iter().map(|x| x.name.as_str())));
    let chosen = STATE.with_borrow_mut(|x| {
        let before = x.targets.get(page.get_target() as usize).map(|x| x.id.clone());
        page.set_target(targets.iter().position(|x| Some(&x.id) == before.as_ref()).unwrap_or(0) as i32);
        x.targets = targets;
        x.chosen.is_some()
    });
    page.set_ready(chosen && !launcher::is_busy() && (account.is_some() || page.get_asks_target()));

    let url = account.as_ref().and_then(|x| x.skin.clone());
    if chosen || STATE.with_borrow_mut(|x| std::mem::replace(&mut x.account, url.clone()) == url) {
        return;
    }
    let slim = account.is_some_and(|x| x.slim);
    work(move || {
        let picture = url.as_deref().and_then(skin::download);
        on_screen(move |window| {
            let current = STATE.with_borrow_mut(|x| {
                let current = x.chosen.is_none() && x.account == url;
                if current {
                    x.shown = picture;
                }
                current
            });
            if current {
                window.global::<Skin>().set_slim(slim);
                draw(window);
            }
        });
    });
}

fn draw(window: &Main) {
    let page = window.global::<Skin>();
    STATE.with_borrow(|x| {
        page.set_has_preview(x.shown.is_some());
        page.set_can_slim(x.shown.as_ref().is_none_or(|x| x.height() != 32));
        if let Some(shown) = &x.shown {
            page.set_preview(Image::from_rgba8(super::pictures::pixels(&skin::front(shown, page.get_slim()).into())));
        }
    });
}

pub fn load(path: PathBuf) {
    let read = || -> Result<(Vec<u8>, RgbaImage)> {
        if path.metadata()?.len() > 1 << 20 {
            return Err("A imagem deve ter até 1 MB.".into());
        }
        let data = std::fs::read(&path)?;
        let picture = skin::read(&data)?;
        Ok((data, picture))
    };
    let Some(window) = super::window() else { return };
    match read() {
        Ok((data, picture)) => {
            let page = window.global::<Skin>();
            if picture.height() == 32 {
                page.set_slim(false);
            }
            page.set_file(paths::name_of(&path).into());
            STATE.with_borrow_mut(|x| (x.chosen, x.shown) = (Some(data), Some(picture)));
            draw(&window);
            refresh(&window);
        }
        Err(error) => shell::fail(&error.text),
    }
}
