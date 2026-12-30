//! Everything of one installation: what it has, its worlds, pictures, logs and options.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use slint::{ComponentHandle, SharedString};

use super::pictures::{self, Fit, From};
use super::{changed, edit, explore, export, gigabytes, installs, names, new, on_screen, pick, rows, shell, work};
use crate::core::content;
use crate::core::files::{self, Content};
use crate::core::installation::{self, Installation, Loader};
use crate::core::job::Result;
use crate::core::settings;
use crate::{ContentRow, Main, Manage, Page, Shell, Shot, WorldRow, launcher, system};

thread_local! {
    static ID: RefCell<String> = const { RefCell::new(String::new()) };
    static CONTENT: RefCell<Vec<Content>> = const { RefCell::new(Vec::new()) };
    static LOGS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
    /// Counts what was read, so a slow answer doesn't replace a newer one.
    static TURN: Cell<u32> = const { Cell::new(0) };
    static WAS_BUSY: Cell<bool> = const { Cell::new(false) };
}

fn current() -> Option<Installation> {
    ID.with_borrow(|x| installation::find(x))
}

/// Runs with the installation of the page, which may have left the list.
fn with(then: impl FnOnce(&Main, Installation)) {
    if let (Some(window), Some(item)) = (super::window(), current()) {
        then(&window, item);
    }
}

/// Opens the page of an installation, from any thread.
pub fn open(id: &str) {
    let id = id.to_string();
    on_screen(move |window| {
        let Some(item) = installation::find(&id) else { return };
        ID.set(id);
        TURN.set(TURN.get() + 1);
        CONTENT.take();
        let manage = window.global::<Manage>();
        manage.set_tab(0);
        manage.set_filter("".into());
        manage.set_content(rows([]));
        manage.set_name(item.name.as_str().into());
        manage.set_java(item.jvm_arguments.clone().unwrap_or_default().into());
        refresh(window);
        shell::go(window, Page::Installation);
    });
}

pub fn entered(_: &Main) {
    read_content();
}

pub fn begin(window: &Main) {
    let manage = window.global::<Manage>();
    manage.on_show_tab(|tab| {
        let Some(window) = super::window() else { return };
        window.global::<Manage>().set_tab(tab);
        match tab {
            0 => read_content(),
            1 => read_worlds(),
            2 => read_pictures(),
            3 => read_logs(),
            _ => {}
        }
    });

    manage.on_filtered(|| {
        if let Some(window) = super::window() {
            show_content(&window);
        }
    });
    manage.on_switch(|path| {
        if let Some(content) = content_at(&path) {
            change(|| files::switch(&content).map(drop));
            read_content();
        }
    });
    manage.on_remove_content(|path| {
        change(|| system::recycle(Path::new(path.as_str())));
        read_content();
    });
    manage.on_update(|path| update(content_at(&path).into_iter().collect()));
    manage.on_update_all(|| update(CONTENT.with_borrow(|x| x.iter().filter(|x| x.update.is_some()).cloned().collect())));
    manage.on_add_files(|| {
        pick(|| {
            let files = system::pick_files("Adicionar conteúdo", ("Mods, texturas e shaders (*.jar, *.zip)", &["jar", "zip"]), true);
            on_screen(move |_| add(&files));
        });
    });
    manage.on_add_content(|| with(|window, item| explore::fill(window, &item)));

    manage.on_backup(|path| {
        with(|_, item| {
            let world = (!path.is_empty()).then(|| PathBuf::from(path.as_str()));
            pick(move || {
                let name = world.as_ref().map_or_else(|| format!("{}-mundos", item.id), |x| crate::core::paths::name_of(x));
                let name = format!("{name}-{}.zip", installation::today());
                if let Some(target) = system::pick_target("Onde guardar o backup", ("Arquivo ZIP (*.zip)", &["zip"]), &name) {
                    launcher::run(move |job| {
                        files::backup(&item, world.as_deref(), &target, job)?;
                        shell::notify("Backup pronto.");
                        Ok(None)
                    });
                }
            });
        });
    });
    manage.on_open_world(|path| launcher::open(path.as_str()));
    manage.on_remove_world(|path| {
        with(|window, _| {
            let name = window.global::<Manage>().get_worlds();
            let name = slint::Model::iter(&name).find(|x| x.path == path).map(|x| x.name).unwrap_or_default();
            shell::confirm(window, &format!("Remover o mundo {name}?"), "Ele vai para a Lixeira do Windows.", "Remover", move || {
                change(|| system::recycle(Path::new(path.as_str())));
                read_worlds();
            });
        });
    });
    manage.on_open_path(|path| launcher::open(path.as_str()));
    manage.on_open_shots(|| with(|_, item| launcher::open_folder(&item.folder().join("screenshots"))));

    manage.on_show_log(show_log);
    manage.on_open_log(|| {
        if let Some(path) = log_now() {
            launcher::open(path);
        }
    });
    manage.on_copy_log(|| {
        let Some(path) = log_now() else { return };
        match files::read_end(&path, LOG).map(|text| system::copy(&text)) {
            Ok(true) => shell::notify("Registro copiado, sem os seus tokens."),
            _ => shell::fail("Não foi possível copiar o registro. Tente de novo."),
        }
    });

    options(&manage);
}

fn options(manage: &Manage) {
    manage.on_rename(|| {
        with(|window, item| {
            let name = window.global::<Manage>().get_name().trim().to_string();
            if !name.is_empty() && name != item.name {
                change(|| installation::change(&item.id, |x| x.name = name));
                shell::notify("Nome salvo.");
            }
        });
    });
    manage.on_choose_picture(|| {
        with(|_, item| {
            pick(move || {
                let Some(file) = system::pick_files("Imagem da instalação", ("Imagens (*.png, *.jpg, *.webp)", &["png", "jpg", "jpeg", "webp"]), false).pop() else { return };
                if let Err(error) = std::fs::read(file).map_err(Into::into).and_then(|x| files::save_picture(&item, &x)) {
                    shell::fail(&error.text);
                }
                changed();
            });
        });
    });
    manage.on_drop_picture(|| {
        with(|_, item| {
            change(|| Ok(std::fs::remove_file(item.picture())?));
        });
    });
    manage.on_save_memory(|| {
        with(|window, item| {
            let manage = window.global::<Manage>();
            let memory = manage.get_own_memory().then(|| manage.get_memory() as i32);
            manage.set_memory_text(gigabytes(manage.get_memory() as i32).into());
            if memory != item.maximum_ram_mb {
                let _ = installation::change(&item.id, |x| x.maximum_ram_mb = memory);
            }
        });
    });
    manage.on_save_java(|| {
        with(|window, item| {
            let typed = window.global::<Manage>().get_java().trim().to_string();
            let typed = (!typed.is_empty()).then_some(typed);
            if typed != item.jvm_arguments {
                let _ = installation::change(&item.id, |x| x.jvm_arguments = typed);
            }
        });
    });
    manage.on_change_version(|| {
        with(|_, item| {
            if launcher::is_running(&item.id) {
                shell::fail("Feche o jogo antes de mudar a versão.");
            } else {
                new::open(new::Purpose::Change(item));
            }
        });
    });
    manage.on_duplicate(|| with(|_, item| launcher::duplicate(item)));
    manage.on_export(|| with(export::open));
    manage.on_remove(|| {
        with(|window, item| {
            if launcher::is_running(&item.id) {
                shell::fail("Feche o jogo antes de remover esta instalação.");
                return;
            }
            let worlds = match item.world_count() {
                0 => String::new(),
                1 => " O mundo dela vai junto.".into(),
                count => format!(" Os {count} mundos dela vão juntos."),
            };
            shell::confirm(window, &format!("Remover {}?", item.name), &format!("A pasta da instalação vai para a Lixeira do Windows.{worlds}"), "Remover", move || {
                change(|| installation::remove(&item.id));
            });
        });
    });
}

/// File changes fail while the game is open; the player sees why.
fn change(action: impl FnOnce() -> Result<()>) -> bool {
    let done = action().is_ok();
    if !done {
        shell::fail("Não foi possível mudar o arquivo. Feche o jogo e tente de novo.");
    }
    changed();
    done
}

pub fn refresh(window: &Main) {
    let manage = window.global::<Manage>();
    if window.global::<Shell>().get_page() == Page::Installation && current().is_none() {
        shell::go(window, Page::Installations);
        return;
    }
    let Some(item) = current() else { return };
    manage.set_item(installs::row(&item));
    manage.set_is_rust(item.is_rust());
    manage.set_can_export(!item.is_rust() && item.loader != Loader::OptiFine);
    manage.set_version_text(format!("{} {}", item.loader_text(), item.minecraft).into());
    let memory = item.maximum_ram_mb.unwrap_or_else(|| settings::get().maximum_ram_mb);
    manage.set_own_memory(item.maximum_ram_mb.is_some());
    manage.set_memory(memory as f32);
    manage.set_memory_text(gigabytes(memory).into());
    // A finished download may have changed the files.
    let busy = launcher::is_busy();
    if WAS_BUSY.replace(busy) && !busy && window.global::<Shell>().get_page() == Page::Installation {
        read_content();
    }
}

// Content

fn content_at(path: &str) -> Option<Content> {
    CONTENT.with_borrow(|x| x.iter().find(|x| x.path.to_string_lossy() == path).cloned())
}

/// Shows the files at once, then their names and pictures, then what has a newer edition.
fn read_content() {
    let Some(item) = current() else { return };
    let turn = TURN.get() + 1;
    TURN.set(turn);
    work(move || {
        let mut found = files::content(&item);
        let show = |found: &Vec<Content>| {
            let found = found.clone();
            on_screen(move |window| {
                if TURN.get() == turn {
                    CONTENT.set(found);
                    show_content(window);
                }
            });
        };
        show(&found);
        if found.is_empty() {
            return;
        }
        let result = content::describe(&mut found).and_then(|()| {
            show(&found);
            content::find_updates(&mut found, &item)
        });
        match result {
            Ok(()) => show(&found),
            Err(_) => on_screen(move |window| {
                if TURN.get() == turn {
                    window.global::<Manage>().set_content_status("Sem conexão com o Modrinth: aparecem só os nomes dos arquivos.".into());
                }
            }),
        }
    });
}

fn show_content(window: &Main) {
    let manage = window.global::<Manage>();
    let filter = manage.get_filter().trim().to_lowercase();
    let old = manage.get_content();
    let mut icons = Vec::new();
    let (list, total, updates) = CONTENT.with_borrow(|all| {
        let list: Vec<ContentRow> = all
            .iter()
            .filter(|x| x.title().to_lowercase().contains(&filter))
            .map(|x| {
                let path: SharedString = x.path.to_string_lossy().as_ref().into();
                let before = slint::Model::iter(&old).find(|y| y.path == path && y.has_icon);
                if before.is_none()
                    && let Some(url) = x.known.as_ref().and_then(|x| x.icon.clone())
                {
                    icons.push((path.clone(), url));
                }
                ContentRow {
                    title: x.title().into(),
                    detail: x.detail().into(),
                    update: x.update.as_ref().map(|x| x.version.as_str().into()).unwrap_or_default(),
                    enabled: x.enabled(),
                    has_icon: before.is_some(),
                    icon: before.map(|x| x.icon).unwrap_or_default(),
                    path,
                }
            })
            .collect();
        (list, all.len(), all.iter().filter(|x| x.update.is_some()).count())
    });
    manage.set_content(rows(list));
    manage.set_updates(updates as i32);
    let mods = current().is_some_and(|x| x.runs_mods());
    manage.set_content_status(match total {
        0 if mods => "Nada aqui ainda. Adicione mods, texturas e shaders do Modrinth ou solte arquivos do seu PC.".into(),
        0 => "Nada aqui ainda. Esta instalação aceita texturas e shaders. Para usar mods, mude a versão em Opções.".into(),
        1 => "1 arquivo".into(),
        count => format!("{count} arquivos").into(),
    });
    for (path, url) in icons {
        let path = path.to_string();
        pictures::show(From::Web(url), (40, 40), Fit::Cover, move |window, picture| {
            edit(&window.global::<Manage>().get_content(), |x| x.path == path, |x| (x.icon, x.has_icon) = (picture.clone(), true));
        });
    }
}

fn update(items: Vec<Content>) {
    if ID.with_borrow(|x| launcher::is_running(x)) {
        shell::fail("Feche o jogo antes de atualizar os mods.");
        return;
    }
    launcher::run(move |job| {
        for item in &items {
            content::update(item, job)?;
        }
        shell::notify(&if let [one] = &items[..] { format!("{} atualizado.", one.title()) } else { format!("{} arquivos atualizados.", items.len()) });
        Ok(None)
    });
}

/// Files the player dropped on the window.
pub fn dropped(path: PathBuf) {
    let Some(window) = super::window() else { return };
    let is_pack = path.extension().is_some_and(|x| x.eq_ignore_ascii_case("mrpack"));
    match window.global::<Shell>().get_page() {
        Page::Installation if !is_pack => add(&[path]),
        Page::Skin => super::skin::load(path),
        _ if is_pack => installs::import(path),
        _ => {}
    }
}

fn add(files: &[PathBuf]) {
    if files.is_empty() {
        return;
    }
    with(|window, item| {
        let mut added = 0;
        if change(|| files::add(&item, files).map(|x| added = x)) {
            match added {
                0 => shell::fail("Nenhum arquivo novo. São aceitos mods .jar, texturas e shaders .zip que ainda não estejam aqui."),
                1 => shell::notify("1 arquivo adicionado."),
                count => shell::notify(&format!("{count} arquivos adicionados.")),
            }
        }
        window.global::<Manage>().set_tab(0);
        read_content();
    });
}

// Worlds, pictures and logs

fn read_worlds() {
    with(|window, item| {
        let worlds = files::worlds(&item);
        let manage = window.global::<Manage>();
        manage.set_worlds_status(match worlds.len() {
            0 => "Nenhum mundo ainda.".into(),
            1 => "1 mundo".into(),
            count => format!("{count} mundos").into(),
        });
        manage.set_worlds(rows(worlds.iter().map(|x| WorldRow { path: x.path.to_string_lossy().as_ref().into(), name: x.name.as_str().into(), detail: x.detail.as_str().into(), ..Default::default() })));
        for world in worlds {
            let Some(from) = world.picture.as_deref().and_then(pictures::file) else { continue };
            let path = world.path.to_string_lossy().into_owned();
            pictures::show(from, (48, 48), Fit::Cover, move |window, picture| {
                edit(&window.global::<Manage>().get_worlds(), |x| x.path == path, |x| (x.picture, x.has_picture) = (picture.clone(), true));
            });
        }
    });
}

fn read_pictures() {
    const MOST: usize = 60;
    with(|window, item| {
        let found = files::pictures(&item);
        let manage = window.global::<Manage>();
        manage.set_shots_status(match found.len() {
            0 => "Nenhuma captura ainda. No jogo, aperte F2.".into(),
            ..=MOST => "Clique para abrir.".into(),
            count => format!("As {MOST} mais novas de {count}.").into(),
        });
        let path = |x: &PathBuf| SharedString::from(x.to_string_lossy().as_ref());
        manage.set_shots(rows(found.iter().take(MOST).map(|x| Shot { path: path(x), ..Default::default() })));
        for file in found.into_iter().take(MOST) {
            let name = file.to_string_lossy().into_owned();
            pictures::show(From::File(file), (248, 140), Fit::Cover, move |window, picture| {
                edit(&window.global::<Manage>().get_shots(), |x| x.path == name, |x| (x.picture, x.has_picture) = (picture.clone(), true));
            });
        }
    });
}

/// How much of the end of a log shows.
const LOG: u64 = 256 << 10;

fn read_logs() {
    with(|window, item| {
        let found = files::logs(&item);
        let manage = window.global::<Manage>();
        manage.set_logs(names(found.iter().map(|x| x.0.as_str())));
        LOGS.set(found.into_iter().map(|x| x.1).collect());
        show_log(0);
    });
}

fn log_now() -> Option<PathBuf> {
    let index = super::window()?.global::<Manage>().get_log_index();
    LOGS.with_borrow(|x| x.get(index as usize).cloned())
}

fn show_log(index: i32) {
    let Some(window) = super::window() else { return };
    let manage = window.global::<Manage>();
    manage.set_log_index(index);
    let text = match log_now() {
        Some(path) => files::read_end(&path, LOG).unwrap_or_else(|_| "Este registro não pôde ser lido.".into()),
        None => "Os registros aparecem depois que você jogar.".into(),
    };
    manage.set_log_lines(names(text.lines()));
    // The end is where a failure shows.
    manage.invoke_log_to_end();
}
