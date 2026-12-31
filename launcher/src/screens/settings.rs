//! Ajustes.

use slint::ComponentHandle;

use super::{changed, gigabytes, shell};
use crate::core::settings::{self, most_ram, suggested_ram, total_ram};
use crate::core::{REPOSITORY, VERSION, discord, legacy, paths};
use crate::{Import, Main, Settings, launcher};

pub fn begin(window: &Main) {
    let page = window.global::<Settings>();
    page.on_save(save);
    page.on_open_data(|| launcher::open(paths::root()));
    page.on_open_site(|| launcher::open(REPOSITORY));
    page.on_import(launcher::bring_legacy);
    page.set_most_memory(most_ram() as f32);
    let import = window.global::<Import>();
    fn answered() {
        settings::change(|x| x.legacy_import_answered = true);
        if let Some(window) = super::window() {
            shell::close_dialog(&window);
        }
    }
    import.on_later(answered);
    import.on_accept(|| {
        answered();
        launcher::bring_legacy();
    });
}

/// Shows what is saved. A size out of the limits comes back corrected.
pub fn fill(window: &Main) {
    let (page, now) = (window.global::<Settings>(), settings::get());
    page.set_memory(now.maximum_ram_mb as f32);
    page.set_memory_text(gigabytes(now.maximum_ram_mb).into());
    page.set_memory_hint(
        format!("Este PC tem {:.0} GB. Para a maioria dos mundos, {} GB bastam; modpacks grandes pedem mais.", total_ram() as f32 / 1024.0, suggested_ram() / 1024).into(),
    );
    page.set_width(now.screen_width.to_string().into());
    page.set_height(now.screen_height.to_string().into());
    page.set_full_screen(now.full_screen);
    page.set_while_playing(now.while_playing);
    page.set_java(now.jvm_arguments.as_str().into());
    page.set_discord(now.discord_presence);
    page.set_animate(now.animates());
    page.set_opening(now.opening_animation);
    page.set_has_legacy(legacy::is_available());
    page.set_about(format!("LuxLauncher {VERSION}, feito por zmalux. Não é um produto oficial do Minecraft e não tem ligação com a Mojang ou a Microsoft.").into());
    refresh(window);
}

pub fn refresh(window: &Main) {
    let text = match discord::user() {
        _ if !settings::get().discord_presence => "Desligado.".into(),
        Some(user) => format!("Conectado como {user}. Seu perfil mostra Minecraft, a versão e o tempo de jogo."),
        None => "Esperando o Discord abrir neste PC.".into(),
    };
    window.global::<Settings>().set_discord_status(text.into());
}

fn save() {
    let Some(window) = super::window() else { return };
    let page = window.global::<Settings>();
    let before = settings::get();
    settings::change(|x| {
        x.maximum_ram_mb = page.get_memory() as i32;
        x.screen_width = page.get_width().trim().parse().unwrap_or(x.screen_width);
        x.screen_height = page.get_height().trim().parse().unwrap_or(x.screen_height);
        x.jvm_arguments = page.get_java().trim().into();
        x.full_screen = page.get_full_screen();
        x.while_playing = page.get_while_playing();
        x.animate_scene = Some(page.get_animate());
        x.opening_animation = page.get_opening();
        x.discord_presence = page.get_discord();
    });
    fill(&window);
    if before.discord_presence != page.get_discord() {
        discord::refresh();
    }
    changed();
}
