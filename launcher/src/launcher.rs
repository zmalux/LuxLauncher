//! What the launcher does for the player: one task at a time, the open game, and what the screens learn about both.

use std::path::Path;
use std::sync::Mutex;

use crate::core::account::Session;
use crate::core::installation::{Installation, Loader};
use crate::core::job::{Job, Kind, Result};
use crate::core::optifine::{self, Release};
use crate::core::versions::{self, Version};
use crate::core::{account, discord, game, installation, legacy, loaders, lock, paths, rust_game, settings, skin};
use crate::screens::{self, shell};

/// Something that happens after a task, when another one can start already.
pub type Then = Option<Box<dyn FnOnce() + Send>>;

static JOB: Mutex<Option<Job>> = Mutex::new(None);
static RUNNING: Mutex<Option<Installation>> = Mutex::new(None);

pub fn is_busy() -> bool {
    lock(&JOB).is_some()
}

/// The game that is open.
pub fn running() -> Option<Installation> {
    lock(&RUNNING).clone()
}

pub fn is_running(id: &str) -> bool {
    lock(&RUNNING).as_ref().is_some_and(|x| x.id == id)
}

pub fn selected() -> Option<Installation> {
    settings::get().installation_id.and_then(|x| installation::find(&x)).or_else(|| installation::all().into_iter().next())
}

pub fn select(id: &str) {
    settings::change(|x| x.installation_id = Some(id.into()));
    screens::changed();
}

pub fn cancel() {
    if let Some(job) = &*lock(&JOB) {
        job.cancel();
    }
}

/// Runs one download or installation, with progress in the bar and errors as a notice.
pub fn run(work: impl FnOnce(&Job) -> Result<Then> + Send + 'static) {
    let job = Job::new(shell::report);
    {
        let mut current = lock(&JOB);
        if current.is_some() {
            shell::notify("Espere a tarefa atual terminar, ou cancele na barra de baixo.");
            return;
        }
        *current = Some(job.clone());
    }
    job.say("Preparando...");
    screens::changed();
    screens::work(move || {
        let result = work(&job);
        *lock(&JOB) = None;
        screens::changed();
        match result {
            Ok(Some(then)) => then(),
            Ok(None) => {}
            Err(error) if error.kind == Kind::Cancelled => shell::notify("Tarefa cancelada."),
            Err(error) => shell::fail(&error.text),
        }
    });
}

/// Loads the game list. Without internet the installations that exist keep working.
pub fn refresh_versions() {
    match versions::get().and_then(|x| installation::follow_latest(x.latest())) {
        Ok(()) => screens::changed(),
        Err(_) => shell::fail("Sem conexão com a Mojang. As versões já instaladas continuam funcionando."),
    }
}

// Installations

/// What an installation runs: a version of the game, and an edition of OptiFine that may already be on this PC.
#[derive(Clone)]
pub struct Wanted {
    pub version: Version,
    pub loader: Loader,
    pub optifine: Option<Release>,
    pub local: Option<std::path::PathBuf>,
}

fn prepare(wanted: &Wanted, job: &Job) -> Result<String> {
    let id = &wanted.version.id;
    match wanted.loader {
        Loader::Vanilla => Ok(id.clone()),
        // It installs when first played, with the account that owns it.
        Loader::Rust if rust_game::supports(id) => Ok(id.clone()),
        Loader::Rust => Err(format!("O Minecraft {id} ainda não existe em Rust.").into()),
        Loader::OptiFine => optifine::install(wanted.optifine.as_ref().ok_or("Escolha uma edição do OptiFine.")?, wanted.local.as_deref(), job),
        loader => loaders::install(loader, id, None, job),
    }
}

pub fn create(name: String, wanted: Wanted, open: bool) {
    run(move |job| {
        let profile = prepare(&wanted, job)?;
        let made = installation::add(&name, &profile, &wanted.version.id, wanted.loader, &wanted.version.channel)?;
        select(&made.id);
        shell::notify(&format!("{name} está pronta para jogar."));
        Ok(open.then(|| Box::new(move || screens::manage::open(&made.id)) as Box<dyn FnOnce() + Send>))
    });
}

/// Moves an installation to another game version or loader. Worlds and mods stay where they are.
pub fn change_version(item: Installation, wanted: Wanted) {
    run(move |job| {
        let profile = prepare(&wanted, job)?;
        let (minecraft, loader) = (wanted.version.id.clone(), wanted.loader);
        installation::change(&item.id, |x| {
            (x.profile, x.minecraft, x.loader, x.channel, x.follows_latest) = (profile, wanted.version.id, wanted.loader, wanted.version.channel, false);
        })?;
        let runs = if loader == Loader::Vanilla { "Minecraft" } else { loader.name() };
        shell::notify(&format!("{} agora usa {runs} {minecraft}.{}", item.name, if item.mod_count() > 0 { " Atualize os mods em Conteúdo." } else { "" }));
        Ok(None)
    });
}

pub fn duplicate(item: Installation) {
    run(move |job| {
        let staging = paths::Staging::new()?;
        let copied = staging.join("copy");
        std::fs::create_dir_all(&copied)?;
        let files = paths::walk(&item.folder());
        for (index, file) in files.iter().enumerate() {
            job.check()?;
            if paths::name_of(file) == "session.lock" {
                continue;
            }
            let target = copied.join(file.strip_prefix(item.folder()).unwrap_or(file));
            paths::parent(&target)?;
            std::fs::copy(file, target)?;
            if index % 10 == 0 {
                job.show(&format!("Copiando {}", item.name), index as f64 / files.len() as f64);
            }
        }
        let copy = installation::add(&format!("{} (cópia)", item.name), &item.profile, &item.minecraft, item.loader, &item.channel)?;
        std::fs::remove_dir(copy.folder())?;
        paths::move_folder(&copied, &copy.folder())?;
        installation::change(&copy.id, |x| (x.maximum_ram_mb, x.jvm_arguments) = (item.maximum_ram_mb, item.jvm_arguments.clone()))?;
        shell::notify(&format!("{} está em Instalações.", copy.name));
        Ok(None)
    });
}

pub fn bring_legacy() {
    run(|job| {
        let adopted = legacy::import(job)?;
        if account::current().is_none()
            && let Some(first) = account::all().first()
        {
            account::select(Some(&first.id));
        }
        shell::notify(&if adopted == 1 { "1 instalação trazida do KoshLauncher.".into() } else { format!("{adopted} instalações trazidas do KoshLauncher.") });
        Ok(None)
    });
}

pub fn apply_skin(data: Vec<u8>, slim: bool, offline: Option<Installation>) {
    run(move |job| {
        job.say("Aplicando a skin...");
        if account::current().is_some() {
            let session = renew()?.ok_or("Entre com uma conta Microsoft.")?;
            skin::upload(&session, &data, slim)?;
            // The new picture shows in the launcher too; without it, the next start shows it.
            let _ = account::refresh_profile();
            shell::notify("Skin enviada. Se o jogo estiver aberto, abra de novo para ver.");
        } else if let Some(item) = offline {
            skin::apply_offline(&item, &settings::get().nickname, &data, job)?;
            shell::notify(&format!("Skin aplicada em {}.", item.name));
        }
        Ok(None)
    });
}

// Playing

fn renew() -> Result<Option<Session>> {
    account::renew().map_err(|x| x.before("Não foi possível usar sua conta. "))
}

pub fn play(id: &str) {
    if running().is_some() {
        shell::notify("Já existe um jogo aberto.");
        return;
    }
    let Some(item) = installation::find(id) else { return };
    select(id);
    let signed_in = account::current().is_some();
    if item.is_rust() && !rust_game::supports(&item.minecraft) {
        shell::fail(&format!("O Minecraft {} em Rust ainda está sendo feito. Por enquanto estão prontas a {}. O que você tem nesta instalação continua guardado.", item.minecraft, rust_game::ready_versions()));
        return;
    }
    if item.is_rust() && !signed_in {
        shell::fail("As versões em Rust pedem uma conta Microsoft que tenha o Minecraft: Java Edition. Entre com ela no menu da conta.");
        return;
    }
    if !signed_in && !account::is_valid_nickname(&settings::get().nickname) {
        shell::fail("Escolha um nick de 3 a 16 letras, números ou _ para jogar offline.");
        return;
    }
    run(move |job| {
        let run = if item.is_rust() { open_rust(&item, job)? } else { open_java(&item, job)? };
        Ok(Some(Box::new(move || follow(item, run))))
    });
}

fn open_java(item: &Installation, job: &Job) -> Result<game::GameRun> {
    let settings = settings::get();
    if settings.account_id.is_some() {
        job.say("Renovando sua conta Microsoft...");
    }
    let session = renew()?.unwrap_or_else(|| Session::offline(&settings.nickname));
    game::start(item, &session, &settings, job, false)
}

fn open_rust(item: &Installation, job: &Job) -> Result<game::GameRun> {
    job.say("Conferindo sua conta Microsoft...");
    let session = renew()?.ok_or("Entre com uma conta Microsoft.")?;
    rust_game::require_owner(&session)?;
    let ready = rust_game::is_ready(&item.minecraft, job)?;
    if !ready || !rust_game::is_current() {
        match rust_game::install(&item.minecraft, &session.id, job) {
            // Without the new game, the one that is here still opens.
            Err(error) if ready && error.is_offline() && rust_game::is_installed() => {}
            result => result?,
        }
    }
    job.say("Abrindo o jogo...");
    rust_game::start(item, Some(&session), &settings::get())
}

/// Stays with the game until it closes.
fn follow(item: Installation, run: game::GameRun) {
    let id = item.id.clone();
    let log = run.log.clone();
    let _ = installation::change(&id, |x| x.last_played = Some(installation::stamp()));
    discord::show(Some(&item));
    *lock(&RUNNING) = Some(item);
    shell::game_started();
    screens::changed();

    let (code, played) = run.wait();
    let _ = installation::change(&id, |x| x.seconds_played += played);
    *lock(&RUNNING) = None;
    discord::show(None);
    shell::game_ended();
    screens::changed();
    if code != 0 {
        shell::offer(&format!("O jogo fechou com o erro {code}. O registro mostra o que aconteceu."), true, "Abrir registro", move || open(&log));
    }
}

/// Opens a folder, file or web page with the program Windows uses for it.
pub fn open(path: impl AsRef<Path>) {
    let path = path.as_ref().to_string_lossy();
    if !crate::system::open(&path) {
        shell::fail(&format!("Não foi possível abrir {path}"));
    }
}

pub fn open_folder(folder: &Path) {
    let _ = std::fs::create_dir_all(folder);
    open(folder);
}
