//! LuxLauncher: Minecraft, its mods and its version in Rust, in one window.
#![windows_subsystem = "windows"]

mod art;
mod core;
mod launcher;
#[cfg(test)]
mod live;
mod screens;
mod system;

slint::include_modules!();

use slint::ComponentHandle;

fn main() -> std::process::ExitCode {
    #[cfg(windows)]
    {
        // Another copy of this program shows Microsoft's page, so the browser leaves the memory with it.
        if std::env::args().nth(1).as_deref() == Some("--sign-in") {
            return std::process::ExitCode::from(system::sign_in::run() as u8);
        }
        system::update::answer_installer();
    }
    match open() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            system::complain(&format!("O LuxLauncher não abriu.\n\n{error}"));
            std::process::ExitCode::FAILURE
        }
    }
}

fn open() -> Result<(), Box<dyn std::error::Error>> {
    // A second start brings the open launcher back instead of writing to the same files twice.
    let root = core::paths::root();
    let id = core::http::hex(&<sha2::Sha256 as sha2::Digest>::digest(root.to_string_lossy().to_lowercase())).to_uppercase();
    if !system::is_first(&format!("LuxLauncher-{}", &id[..16]), || screens::on_screen(screens::shell::bring_back)) {
        return Ok(());
    }
    std::fs::create_dir_all(root).map_err(|x| format!("Não foi possível abrir a pasta de dados do LuxLauncher. {x}"))?;

    let backend = slint::BackendSelector::new().backend_name("winit".into()).renderer_name("software".into());
    #[cfg(windows)]
    let backend = {
        use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
        backend.with_winit_window_attributes_hook(|x| x.with_undecorated_shadow(true))
    };
    backend.select()?;
    slint::set_xdg_app_id("LuxLauncher")?;

    let window = Main::new()?;
    window.global::<Icons>().on_path(|name| art::path(&name).into());
    window.global::<Icons>().on_cut(|text, limit| text.chars().take(limit.max(0) as usize).collect::<String>().into());
    screens::begin(&window);
    screens::changed();
    screens::home::open(&window, begin);
    window.show()?;
    slint::run_event_loop_until_quit()?;

    #[cfg(windows)]
    system::update::apply_when_closed(screens::shell::reopens());
    Ok(())
}

/// What can wait until the window is on the screen.
fn begin() {
    screens::work(|| {
        core::paths::delete_quietly(&core::paths::root().join("Staging"));
        core::discord::start(screens::changed);
        screens::work(screens::notes::load);
        launcher::refresh_versions();
        if core::legacy::is_available() && !core::settings::get().legacy_import_answered {
            screens::on_screen(|window| screens::shell::open_dialog(window, Dialog::Import));
        }
        screens::pictures::clean();
        #[cfg(windows)]
        keep_updated();
    });
}

/// Looks for a new launcher now and every hour. When it can't, it tries again sooner: in ten seconds, then in a minute.
#[cfg(windows)]
fn keep_updated() {
    const HOUR: u64 = 3600;
    let mut soon = 10;
    // Right after a change the updater may still be at work.
    if !system::update::is_installed() {
        std::thread::sleep(std::time::Duration::from_secs(10));
    }
    while system::update::is_installed() {
        let found = system::update::download();
        let wait = if found.is_ok() { HOUR } else { soon };
        soon = if found.is_ok() { 10 } else { (soon * 6).min(HOUR) };
        if let Ok(Some(version)) = found {
            let text = format!("O {} {version} está pronto. Ele entra quando você fechar o launcher.", core::NAME);
            screens::shell::offer(&text, false, "Atualizar agora", screens::shell::restart);
        }
        std::thread::sleep(std::time::Duration::from_secs(wait));
    }
}
