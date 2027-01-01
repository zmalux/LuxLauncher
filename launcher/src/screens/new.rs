//! The dialog that makes an installation, starts a modpack, or moves an installation to another version.

use std::cell::RefCell;
use std::sync::Arc;

use slint::ComponentHandle;

use super::{on_screen, pick, rows, shell, work};
use crate::core::installation::{Installation, Loader};
use crate::core::job::Result;
use crate::core::optifine::{self, Release};
use crate::core::versions::{self, Manifest, Version};
use crate::core::{loaders, rust_game};
use crate::launcher::{self, Wanted};
use crate::{Dialog, LoaderRow, Main, New, VersionRow, system};

pub enum Purpose {
    Installation,
    /// A loader is needed, and the content comes next.
    Modpack,
    /// An installation of the version the player was reading about.
    Version(String),
    Change(Installation),
}

#[derive(Default)]
struct State {
    all: Option<Arc<Manifest>>,
    shown: Vec<Version>,
    choices: Vec<Loader>,
    available: Vec<Loader>,
    /// Whose servers have not said yet whether they have the version, and those that did not answer.
    asked: Vec<Loader>,
    silent: Vec<Loader>,
    editions: Vec<Release>,
    loader: Loader,
    modpack: bool,
    change: Option<Installation>,
    /// The version to show when the list arrives.
    wanted: Option<String>,
    named: bool,
    turn: u32,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

const CHANNELS: [&str; 4] = ["release", "snapshot", "old_beta", "old_alpha"];

pub fn open(purpose: Purpose) {
    let Some(window) = super::window() else { return };
    let new = window.global::<New>();
    let mut state = State { turn: STATE.with_borrow(|x| x.turn) + 1, choices: Loader::ALL.to_vec(), ..Default::default() };
    let (heading, action) = match purpose {
        Purpose::Installation => ("Nova instalação", "Criar instalação"),
        Purpose::Modpack => {
            state.modpack = true;
            state.choices.retain(|x| x.runs_mods());
            state.loader = Loader::Fabric;
            ("Novo modpack", "Criar modpack")
        }
        Purpose::Version(id) => {
            state.wanted = Some(id);
            ("Nova instalação", "Criar instalação")
        }
        Purpose::Change(item) => {
            (state.wanted, state.loader) = (Some(item.minecraft.clone()), item.loader);
            state.change = Some(item);
            ("Mudar versão", "Mudar versão")
        }
    };
    new.set_heading(heading.into());
    new.set_action(action.into());
    new.set_asks_name(state.change.is_none());
    new.set_filter("".into());
    new.set_channel(0);
    new.set_versions(rows([]));
    new.set_version(-1);
    new.set_name("".into());
    new.set_status("Carregando as versões...".into());
    new.set_optifine(rows([]));
    let turn = state.turn;
    STATE.set(state);
    show_choices(&window);
    shell::open_dialog(&window, Dialog::New);
    work(move || {
        let manifest = versions::get();
        on_screen(move |window| {
            if STATE.with_borrow(|x| x.turn != turn) {
                return;
            }
            let new = window.global::<New>();
            match manifest {
                Ok(manifest) => {
                    let wanted = STATE.with_borrow_mut(|x| {
                        x.all = Some(manifest.clone());
                        x.wanted.clone()
                    });
                    if let Some(found) = wanted.and_then(|x| manifest.find(&x)) {
                        new.set_channel(CHANNELS.iter().position(|x| *x == found.channel).unwrap_or(0) as i32);
                    }
                    show_versions(window);
                }
                Err(error) => new.set_status(format!("A lista de versões não carregou. {}", error.text).into()),
            }
        });
    });
}

pub fn begin(window: &Main) {
    let new = window.global::<New>();
    fn with(then: impl FnOnce(&Main)) {
        if let Some(window) = super::window() {
            then(&window);
        }
    }
    new.on_filtered(|| with(show_versions));
    new.on_choose_version(|index| with(|window| choose(window, index)));
    new.on_choose_loader(|index| {
        with(|window| {
            STATE.with_borrow_mut(|x| x.loader = x.choices[index as usize]);
            show_choices(window);
        });
    });
    new.on_name_edited(|| {
        with(|window| {
            let named = !window.global::<New>().get_name().trim().is_empty();
            STATE.with_borrow_mut(|x| x.named = named);
        });
    });
    new.on_accept(|| with(accept));
    new.on_local_optifine(|| {
        pick(|| {
            let Some(file) = system::pick_files("Escolha o instalador do OptiFine", ("OptiFine (*.jar)", &["jar"]), false).pop() else { return };
            // The file's own name says which version it is for.
            let release = Release::parse(&crate::core::paths::name_of(&file));
            on_screen(move |window| {
                let release = match release {
                    Ok(release) => release,
                    Err(error) => return window.global::<New>().set_status(error.text.into()),
                };
                shell::close_dialog(window);
                let version = Version { id: release.minecraft.clone(), channel: "release".into(), ..Default::default() };
                let wanted = Wanted { version, loader: Loader::OptiFine, local: Some(file), optifine: Some(release) };
                match STATE.with_borrow(|x| x.change.clone()) {
                    Some(item) => launcher::change_version(item, wanted),
                    None => launcher::create(format!("OptiFine {}", wanted.version.id), wanted, false),
                }
            });
        });
    });
}

fn show_versions(window: &Main) {
    let new = window.global::<New>();
    let (filter, channel) = (new.get_filter().trim().to_lowercase(), CHANNELS[new.get_channel().clamp(0, 3) as usize]);
    let index = STATE.with_borrow_mut(|state| {
        let before = state.shown.get(new.get_version().max(0) as usize).map(|x| x.id.clone()).or_else(|| state.wanted.clone());
        state.shown = match &state.all {
            Some(all) => all.versions.iter().filter(|x| x.channel == channel && x.id.to_lowercase().contains(&filter)).cloned().collect(),
            None => return -1,
        };
        new.set_versions(rows(state.shown.iter().map(|x| VersionRow { id: x.id.as_str().into(), date: x.date().into() })));
        if state.shown.is_empty() { -1 } else { state.shown.iter().position(|x| Some(&x.id) == before.as_ref()).unwrap_or(0) as i32 }
    });
    // The chosen one is on the screen.
    new.set_scroll(-(index as f32 * 36.0 - 144.0).max(0.0));
    choose(window, index);
}

/// Shows which loaders work with the version. What needs no one else's answer can be chosen at once, and each
/// loader as its server answers.
fn choose(window: &Main, index: i32) {
    let new = window.global::<New>();
    new.set_version(index);
    let chosen = STATE.with_borrow_mut(|x| {
        x.turn += 1;
        x.available.clear();
        x.asked.clear();
        x.silent.clear();
        x.editions.clear();
        let version = x.shown.get(usize::try_from(index).ok()?)?.id.clone();
        x.available.push(Loader::Vanilla);
        if rust_game::supports(&version) {
            x.available.push(Loader::Rust);
        }
        x.asked = x.choices.iter().copied().filter(|x| !matches!(x, Loader::Vanilla | Loader::Rust)).collect();
        Some((x.turn, version, x.asked.clone()))
    });
    new.set_optifine(rows([]));
    show_choices(window);
    let Some((turn, version, asked)) = chosen else { return };
    show_asked(window);
    for loader in asked {
        let version = version.clone();
        work(move || {
            let (found, editions) = match loader {
                Loader::OptiFine => match editions(&version) {
                    Ok(editions) => (Ok(!editions.is_empty()), editions),
                    Err(error) => (Err(error), Vec::new()),
                },
                loader => (loaders::supports(loader, &version), Vec::new()),
            };
            on_screen(move |window| {
                if STATE.with_borrow_mut(|x| x.turn == turn && x.answered(loader, found, editions)) {
                    if loader == Loader::OptiFine {
                        let new = window.global::<New>();
                        new.set_optifine(STATE.with_borrow(|x| rows(x.editions.iter().map(|x| x.text().into()).collect::<Vec<_>>())));
                        new.set_optifine_index(0);
                    }
                    show_choices(window);
                    show_asked(window);
                }
            });
        });
    }
}

impl State {
    /// Takes what a loader's server said about the version. Whether it was still waited for.
    fn answered(&mut self, loader: Loader, found: Result<bool>, editions: Vec<Release>) -> bool {
        let Some(at) = self.asked.iter().position(|x| *x == loader) else { return false };
        self.asked.remove(at);
        match found {
            Ok(true) => self.available.push(loader),
            Ok(false) => {}
            Err(_) => self.silent.push(loader),
        }
        if loader == Loader::OptiFine {
            self.editions = editions;
        }
        // The chosen one does not have this version: the first that does takes its place.
        if self.asked.is_empty()
            && !self.available.contains(&self.loader)
            && let Some(first) = self.choices.iter().find(|x| self.available.contains(x))
        {
            self.loader = *first;
        }
        true
    }

    /// What is still being asked, or what came of it.
    fn status(&self) -> String {
        let names = |of: &[Loader]| of.iter().map(|x| x.name()).collect::<Vec<_>>().join(", ");
        if !self.asked.is_empty() {
            format!("Procurando {}...", names(&self.asked))
        } else if !self.silent.is_empty() {
            format!("Sem resposta agora: {}. Escolha a versão de novo para tentar outra vez.", names(&self.silent))
        } else if !self.available.iter().any(|x| loaders::PUBLISHED.contains(x)) {
            "Nenhum loader de mods foi publicado para esta versão.".into()
        } else {
            String::new()
        }
    }
}

fn show_asked(window: &Main) {
    window.global::<New>().set_status(STATE.with_borrow(State::status).into());
}

/// The editions of OptiFine for a version, with the finished ones first. The list of the site is read once.
fn editions(version: &str) -> Result<Vec<Release>> {
    static CATALOG: std::sync::Mutex<Option<Arc<Vec<Release>>>> = std::sync::Mutex::new(None);
    let mut known = crate::core::lock(&CATALOG);
    if known.is_none() {
        *known = Some(Arc::new(optifine::catalog()?));
    }
    let mut found: Vec<Release> = known.iter().flat_map(|x| x.iter()).filter(|x| x.minecraft == version).cloned().collect();
    found.sort_by_key(|x| x.preview);
    Ok(found)
}

fn show_choices(window: &Main) {
    let new = window.global::<New>();
    STATE.with_borrow(|state| {
        let version = state.shown.get(new.get_version().max(0) as usize).filter(|_| new.get_version() >= 0);
        new.set_loaders(rows(state.choices.iter().map(|x| LoaderRow {
            name: x.name().into(),
            text: match x {
                Loader::Vanilla => "Sem mods",
                Loader::Rust => "Em Rust",
                x => x.name(),
            }
            .into(),
            available: state.available.contains(x),
        })));
        new.set_loader(state.choices.iter().position(|x| *x == state.loader).map_or(-1, |x| x as i32));
        new.set_is_optifine(state.loader == Loader::OptiFine);
        new.set_ready(version.is_some() && state.available.contains(&state.loader));
        let id = version.map_or("", |x| x.id.as_str());
        new.set_hint(match state.loader {
            Loader::Rust if id == rust_game::NEWEST => "A versão mais nova, em Rust. Entra em servidores da 1.16.2 até ela. Depois de entrar uma vez com uma conta que tem o jogo, dá para jogar sozinho com um nick.".into(),
            Loader::Rust => format!("O Minecraft {id} em Rust, com os blocos, os mundos e as regras dele. Depois de entrar uma vez com uma conta que tem o jogo, dá para jogar sozinho com um nick.").into(),
            _ => "".into(),
        });
        if !state.named && !id.is_empty() {
            new.set_name(name(state.modpack, state.loader, id).into());
        }
    });
}

fn name(modpack: bool, loader: Loader, version: &str) -> String {
    match loader {
        _ if modpack => "Meu modpack".into(),
        Loader::Vanilla => format!("Minecraft {version}"),
        Loader::Rust => format!("Minecraft {version} em Rust"),
        loader => format!("{} {version}", loader.name()),
    }
}

fn accept(window: &Main) {
    let new = window.global::<New>();
    let Some((wanted, modpack, change)) = STATE.with_borrow(|x| {
        let version = x.shown.get(usize::try_from(new.get_version()).ok()?)?.clone();
        let optifine = x.editions.get(new.get_optifine_index().max(0) as usize).cloned();
        Some((Wanted { version, loader: x.loader, optifine, local: None }, x.modpack, x.change.clone()))
    }) else {
        return;
    };
    shell::close_dialog(window);
    if let Some(item) = change {
        launcher::change_version(item, wanted);
        return;
    }
    let typed = new.get_name().trim().to_string();
    let name = if typed.is_empty() { name(modpack, wanted.loader, &wanted.version.id) } else { typed };
    launcher::create(name, wanted, modpack);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_loader_holds_no_other_back() {
        let mut state = State {
            choices: Loader::ALL.to_vec(),
            available: vec![Loader::Vanilla, Loader::Rust],
            asked: vec![Loader::Fabric, Loader::OptiFine],
            loader: Loader::OptiFine,
            ..Default::default()
        };
        assert!(state.answered(Loader::Fabric, Ok(true), Vec::new()));
        assert!(state.available.contains(&Loader::Fabric));
        assert_eq!((state.loader, state.status().as_str()), (Loader::OptiFine, "Procurando OptiFine..."));

        assert!(state.answered(Loader::OptiFine, Err("offline".into()), Vec::new()));
        assert!(state.loader == Loader::Vanilla && state.status().starts_with("Sem resposta agora: OptiFine."));
        assert!(!state.answered(Loader::OptiFine, Ok(true), Vec::new()));
    }
}
