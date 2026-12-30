//! Looks for mods, modpacks, textures, shaders and worlds, and installs them.

use std::cell::RefCell;
use std::collections::HashSet;

use slint::{ComponentHandle, Model};

use super::pictures::{self, Fit, From};
use super::{edit, names, on_screen, rows, shell, work};
use crate::core::catalog::{self, Kind, PAGE, Project, Search, Sort, Source};
use crate::core::installation::{self, Installation};
use crate::core::{content, files, modpack};
use crate::{Explore, FoundRow, Main, Page, Shell, launcher};

#[derive(Default)]
struct State {
    results: Vec<Project>,
    targets: Vec<Installation>,
    installed: HashSet<String>,
    /// Counts the searches, so a slow answer doesn't replace a newer one.
    turn: u32,
    more: bool,
    loading: bool,
    was_busy: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

const KINDS: [Kind; 5] = [Kind::Mod, Kind::Modpack, Kind::ResourcePack, Kind::Shader, Kind::World];

fn sources() -> Vec<Source> {
    if catalog::curseforge_key().is_some() { vec![Source::Modrinth, Source::CurseForge] } else { vec![Source::Modrinth] }
}

fn source(explore: &Explore) -> Source {
    sources().get(explore.get_source() as usize).copied().unwrap_or_default()
}

fn kind(explore: &Explore) -> Kind {
    KINDS[explore.get_kind().clamp(0, 4) as usize]
}

fn target(explore: &Explore) -> Option<Installation> {
    if kind(explore) == Kind::Modpack {
        return None;
    }
    STATE.with_borrow(|x| x.targets.get(explore.get_target() as usize).cloned())
}

pub fn begin(window: &Main) {
    let explore = window.global::<Explore>();
    explore.set_sources(names(sources().iter().map(|x| if *x == Source::Modrinth { "Modrinth" } else { "CurseForge" })));
    fn search_again() {
        if let Some(window) = super::window() {
            show_targets(&window);
            search(&window, false);
        }
    }
    explore.on_search(search_again);
    explore.on_kind_changed(search_again);
    explore.on_target_changed(search_again);
    explore.on_source_changed(|| {
        if let Some(window) = super::window() {
            let explore = window.global::<Explore>();
            explore.set_has_worlds(source(&explore) == Source::CurseForge);
            if kind(&explore) == Kind::World && source(&explore) != Source::CurseForge {
                explore.set_kind(0);
            }
        }
        search_again();
    });
    explore.on_near_end(|| {
        if let Some(window) = super::window()
            && STATE.with_borrow(|x| x.more && !x.loading)
        {
            search(&window, true);
        }
    });
    explore.on_open(|id| {
        if let Some(project) = found(&id) {
            launcher::open(&project.page);
        }
    });
    explore.on_install(|id| {
        if let (Some(window), Some(project)) = (super::window(), found(&id)) {
            install(&window.global::<Explore>(), project);
        }
    });
}

fn found(id: &str) -> Option<Project> {
    STATE.with_borrow(|x| x.results.iter().find(|x| x.id == id).cloned())
}

/// The page opened. The first time it searches.
pub fn entered(window: &Main) {
    show_targets(window);
    if STATE.with_borrow(|x| x.turn == 0) { search(window, false) } else { mark_installed(window) }
}

/// Opens ready to add content to this installation.
pub fn fill(window: &Main, item: &Installation) {
    launcher::select(&item.id);
    let explore = window.global::<Explore>();
    explore.set_kind(if item.runs_mods() { 0 } else { 2 });
    explore.set_query("".into());
    show_targets(window);
    if let Some(at) = STATE.with_borrow(|x| x.targets.iter().position(|x| x.id == item.id)) {
        explore.set_target(at as i32);
    }
    search(window, false);
    shell::go(window, Page::Explore);
}

pub fn refresh(window: &Main) {
    let busy = launcher::is_busy();
    let ended = STATE.with_borrow_mut(|x| std::mem::replace(&mut x.was_busy, busy)) && !busy;
    if window.global::<Shell>().get_page() == Page::Explore {
        show_targets(window);
        if ended {
            mark_installed(window);
        }
    }
}

/// Mods only go where a loader can run them.
fn show_targets(window: &Main) {
    let explore = window.global::<Explore>();
    let kind = kind(&explore);
    let choices: Vec<_> = installation::recent().into_iter().filter(|x| !x.is_rust() && (kind != Kind::Mod || x.runs_mods())).collect();
    let before = STATE.with_borrow(|x| x.targets.get(explore.get_target() as usize).map(|x| x.id.clone()));
    let at = |id: Option<String>| choices.iter().position(|x| Some(&x.id) == id.as_ref());
    let target = at(before).or_else(|| at(launcher::selected().map(|x| x.id))).unwrap_or(0);
    explore.set_targets(names(choices.iter().map(|x| x.name.as_str())));
    explore.set_target(target as i32);
    STATE.with_borrow_mut(|x| x.targets = choices);
}

/// `more` asks for the next page of the same search.
fn search(window: &Main, more: bool) {
    let explore = window.global::<Explore>();
    let into = target(&explore);
    let (turn, skip) = STATE.with_borrow_mut(|x| {
        if !more {
            x.turn += 1;
        }
        x.loading = true;
        (x.turn, if more { x.results.len() } else { 0 })
    });
    if !more {
        explore.set_status("Buscando...".into());
    }
    let search = Search {
        source: source(&explore),
        text: explore.get_query().trim().into(),
        kind: kind(&explore),
        minecraft: into.as_ref().map(|x| x.minecraft.clone()),
        loader: into.as_ref().map(|x| x.loader),
        sort: [Sort::Relevance, Sort::Downloads, Sort::Updated, Sort::Newest][explore.get_sort().clamp(0, 3) as usize],
        skip,
    };
    work(move || {
        let answer = catalog::search(&search);
        on_screen(move |window| {
            if STATE.with_borrow(|x| x.turn != turn) {
                return;
            }
            STATE.with_borrow_mut(|x| x.loading = false);
            let explore = window.global::<Explore>();
            let found = match answer {
                Ok(found) => found,
                Err(error) => {
                    STATE.with_borrow_mut(|x| x.more = false);
                    if !more {
                        explore.set_status(format!("A busca falhou. {}", error.text).into());
                    }
                    return;
                }
            };
            show(window, found, more);
            if !more {
                explore.set_scroll(0.0);
                explore.set_status(status(&search, into.as_ref()).into());
                mark_installed(window);
            }
        });
    });
}

fn status(search: &Search, into: Option<&Installation>) -> String {
    let nothing = STATE.with_borrow(|x| x.results.is_empty());
    match into {
        None if nothing => "Nada encontrado.".into(),
        Some(item) if nothing => format!("Nada encontrado para {}. Tente outro nome ou outra instalação.", item.name),
        _ if search.kind == Kind::Modpack => "Cada modpack vira uma instalação separada, com os próprios mundos.".into(),
        None => "Crie uma instalação com Fabric, Forge, NeoForge ou Quilt para usar mods.".into(),
        Some(item) => format!("Mostrando o que funciona em {}, Minecraft {}.", item.name, item.minecraft),
    }
}

fn show(window: &Main, found: Vec<Project>, more: bool) {
    let full = found.len() == PAGE;
    let new = STATE.with_borrow_mut(|x| {
        if !more {
            x.results.clear();
        }
        x.more = full;
        let shown: HashSet<String> = x.results.iter().map(|x| x.id.clone()).collect();
        let new: Vec<Project> = found.into_iter().filter(|x| !shown.contains(&x.id)).collect();
        x.results.extend(new.iter().cloned());
        new
    });
    let made = STATE.with_borrow(|state| {
        let row = |x: &Project| FoundRow {
            id: x.id.as_str().into(),
            name: x.name.as_str().into(),
            author: x.author.as_str().into(),
            summary: x.summary.as_str().into(),
            downloads: x.downloads_text().into(),
            installed: state.installed.contains(&x.id),
            ..Default::default()
        };
        new.iter().map(row).collect::<Vec<_>>()
    });
    let explore = window.global::<Explore>();
    let list = explore.get_results();
    match list.as_any().downcast_ref::<slint::VecModel<FoundRow>>() {
        Some(list) if more => list.extend(made),
        _ => explore.set_results(rows(made)),
    }
    for project in new {
        let Some(url) = project.icon else { continue };
        pictures::show(From::Web(url), (56, 56), Fit::Cover, move |window, picture| {
            edit(&window.global::<Explore>().get_results(), |x| x.id == project.id, |x| (x.icon, x.has_icon) = (picture.clone(), true));
        });
    }
}

/// Finds what of the list the installation already has. Installing still works without the marks.
fn mark_installed(window: &Main) {
    let Some(into) = target(&window.global::<Explore>()) else { return };
    work(move || {
        let mut content = files::content(&into);
        if content::describe(&mut content).is_err() {
            return;
        }
        let installed: HashSet<String> = content.into_iter().filter_map(|x| Some(x.known?.project)).collect();
        on_screen(move |window| {
            let explore = window.global::<Explore>();
            if target(&explore).is_none_or(|x| x.id != into.id) {
                return;
            }
            edit(&explore.get_results(), |x| x.installed != installed.contains(x.id.as_str()), |x| x.installed = !x.installed);
            STATE.with_borrow_mut(|x| x.installed = installed);
        });
    });
}

fn install(explore: &Explore, project: Project) {
    let source = source(explore);
    if project.kind == Kind::Modpack {
        launcher::run(move |job| {
            let item = modpack::install(source, &project, None, job)?;
            launcher::select(&item.id);
            shell::notify(&format!("{} está pronto para jogar.", project.name));
            Ok(None)
        });
        return;
    }
    let Some(into) = target(explore) else {
        shell::fail("Crie primeiro uma instalação com Fabric, Forge, NeoForge ou Quilt.");
        return;
    };
    launcher::run(move |job| {
        let (name, place) = (&project.name, &into.name);
        shell::notify(&match catalog::install(source, &project, &into, job)? {
            0 => format!("{name} já estava em {place}."),
            1 => format!("{name} instalado em {place}."),
            added => format!("{name} instalado em {place}, com {} mod(s) de que ele precisa.", added - 1),
        });
        Ok(None)
    });
}
