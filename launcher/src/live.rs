//! Checks with today's files from Mojang, the loaders and Modrinth. They need internet and a few GB, so they only run when asked:
//! `cargo test --release -- --ignored --nocapture live::notes`. LUXLAUNCHER_DATA says where the files go.

use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::core::account::Session;
use crate::core::catalog::{self, Kind, PAGE, Search, Sort, Source};
use crate::core::installation::{self, Installation, Loader};
use crate::core::job::{Job, Result};
use crate::core::notes::{self, Block};
use crate::core::settings::Settings;
use crate::core::{content, files, game, http, loaders, modpack, optifine, paths, rust_game, versions};

fn job() -> Job {
    let shown = Mutex::new(String::new());
    Job::new(move |text, _| {
        let mut shown = shown.lock().unwrap();
        let start: String = text.chars().take(24).collect();
        if *shown != start {
            println!("     {text}");
            *shown = start;
        }
    })
}

#[test]
#[ignore = "uses the internet"]
fn notes() -> Result<()> {
    let all = notes::list()?;
    println!("{} versions have notes, the newest is {}", all.len(), all[0].version);
    assert!(all.len() > 300);
    let old = all.iter().rfind(|x| x.release).unwrap();
    let release = all.iter().find(|x| x.release).unwrap();
    for note in [&all[0], release, old] {
        println!("{} is at {}, its picture at {:?}", note.version, note.path, note.picture);
        let blocks = notes::read(note)?;
        println!("{}: {} paragraphs, {}", note.version, blocks.len(), notes::page(note));
        for block in blocks.iter().take(12) {
            println!("     {block:?}");
        }
        assert!(!blocks.is_empty());
        for block in &blocks {
            if let Block::Text(text) | Block::Item { text, .. } = block {
                assert!(slint::StyledText::from_markdown(text).is_ok(), "{text}");
                assert!(!text.contains("</") && !text.contains("&amp;"), "{text}");
            }
        }
    }
    let picture = http::bytes(release.picture.as_ref().unwrap())?;
    assert!(image::load_from_memory(&picture).is_ok());
    Ok(())
}

fn install(loader: Loader, minecraft: &str) -> Result<String> {
    let job = job();
    let profile = match loader {
        Loader::Vanilla => minecraft.into(),
        Loader::OptiFine => optifine::install(optifine::catalog()?.iter().find(|x| x.minecraft == minecraft && !x.preview).ok_or("no edition")?, None, &job)?,
        loader => loaders::install(loader, minecraft, None, &job)?,
    };
    let made = game::install(&profile, &job)?;
    assert!(paths::version_file(&profile, "json").is_file() && game::java(&made)?.is_file());
    println!("PASS {} {minecraft} installs as {profile}", loader.name());
    Ok(profile)
}

#[test]
#[ignore = "uses the internet"]
fn installs_every_loader() -> Result<()> {
    let all = versions::get()?;
    assert!(all.versions.len() > 900 && all.find("rd-132211").is_some());
    for loader in loaders::PUBLISHED {
        assert!(!loaders::supports(loader, "rd-132211")?);
    }
    for (loader, minecraft) in [(Loader::Fabric, "1.20.1"), (Loader::Forge, "1.20.1"), (Loader::Forge, "1.8.9"), (Loader::Quilt, "1.20.1"), (Loader::NeoForge, "1.21.1"), (Loader::OptiFine, "1.20.1"), (Loader::Vanilla, all.latest())] {
        install(loader, minecraft)?;
    }
    Ok(())
}

/// LUX_MESA is a folder with a software OpenGL, for a PC without a graphics card.
#[test]
#[ignore = "uses the internet"]
fn opens_the_game() -> Result<()> {
    for (loader, minecraft) in [(Loader::Vanilla, "1.20.1"), (Loader::Fabric, "1.20.1"), (Loader::Forge, "1.20.1"), (Loader::OptiFine, "1.20.1"), (Loader::Vanilla, "1.8.9")] {
        let profile = install(loader, minecraft)?;
        if let Some(mesa) = std::env::var_os("LUX_MESA") {
            let java = game::java(&game::Profile::load(&profile)?)?;
            for file in paths::list(Path::new(&mesa)) {
                std::fs::copy(&file, java.with_file_name(paths::name_of(&file)))?;
            }
        }
        let item = Installation { id: format!("demo-{profile}"), name: profile.clone(), profile: profile.clone(), minecraft: minecraft.into(), loader, ..Default::default() };
        let settings = Settings { screen_width: 854, screen_height: 480, maximum_ram_mb: 2048, ..Default::default() };
        let mut run = game::start(&item, &Session::offline("LuxTest"), &settings, &job(), true)?;
        let start = Instant::now();
        let ready = |x: &str| ["Sound engine started", "OpenAL initialized", "Created: ", "minecraft:textures/atlas"].iter().any(|y| x.contains(y));
        while run.is_open() && !ready(&run.tail()) && start.elapsed() < Duration::from_secs(100) {
            std::thread::sleep(Duration::from_millis(300));
        }
        let (opened, tail, alone) = (ready(&run.tail()), run.tail(), !run.is_open());
        run.kill();
        let (code, _) = run.wait();
        if !opened {
            let crashes = paths::list(&item.folder()).into_iter().chain(paths::list(&item.folder().join("crash-reports"))).filter(|x| x.is_file());
            for file in crashes {
                println!("{}\n{}", file.display(), std::fs::read_to_string(&file).unwrap_or_default().lines().take(60).collect::<Vec<_>>().join("\n"));
            }
        }
        assert!(opened, "{profile} did not open, code {code}, closed by itself: {alone}\n{tail}");
        println!("PASS {profile} opens in {} s", start.elapsed().as_secs());
    }
    Ok(())
}

#[test]
#[ignore = "uses the internet"]
fn opens_the_rust_game() -> Result<()> {
    let start = Instant::now();
    // LUX_VERSION: the older version to open beside the newest.
    let version = std::env::var("LUX_VERSION").unwrap_or("1.16.5".into());
    let mut items = vec![rust_game::main_installation()];
    if version != rust_game::NEWEST {
        items.push(Installation { id: "old-rust".into(), minecraft: version.clone(), profile: version, loader: Loader::Rust, ..Default::default() });
    }
    for item in &items {
        rust_game::install(&item.minecraft, "test", &job())?;
        assert!(rust_game::is_current() && rust_game::is_ready(&item.minecraft, &job())?);
    }
    println!("PASS the Rust game is prepared in {} s", start.elapsed().as_secs());
    for item in items {
        let mut run = rust_game::start(&item, None, &Settings { nickname: "LuxTest".into(), ..Default::default() })?;
        let start = Instant::now();
        while run.is_open() && !run.tail().contains("first frame") && start.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_millis(200));
        }
        let tail = run.tail();
        run.kill();
        run.wait();
        assert!(tail.contains("first frame"), "{} shows nothing\n{tail}", item.minecraft);
        println!("PASS {} in Rust shows its first frame", item.minecraft);
    }
    Ok(())
}

/// A real modpack, as a player would make it: an old mod, its update, more mods, exported and imported again.
#[test]
#[ignore = "uses the internet"]
fn makes_a_modpack() -> Result<()> {
    let job = job();
    let profile = loaders::install(Loader::Fabric, "1.20.1", None, &job)?;
    let item = installation::add("Pacote da Lua", &profile, "1.20.1", Loader::Fabric, "release")?;
    const OLD: &str = "https://cdn.modrinth.com/data/AANobbMI/versions/vgceLbdH/sodium-fabric-mc1.20-0.4.10%2Bbuild.27.jar";
    let old = item.folder().join("mods/sodium-old.jar");
    http::fetch(OLD, &old, &http::Hash::Unknown, &job, "Sodium")?;
    let read = || -> Result<Vec<files::Content>> {
        let mut found = files::content(&item);
        content::describe(&mut found)?;
        content::find_updates(&mut found, &item)?;
        Ok(found)
    };
    let found = read()?;
    assert!(found.len() == 1 && found[0].title() == "Sodium" && found[0].update.is_some(), "{found:?}");
    content::update(&found[0], &job)?;
    let found = read()?;
    assert!(found.len() == 1 && found[0].update.is_none() && !old.exists(), "{found:?}");

    let search = |text: &str, kind: Kind, loader: Option<Loader>, sort: Sort, skip: usize| catalog::search(&Search { source: Source::Modrinth, text: text.into(), kind, minecraft: Some("1.20.1".into()), loader, sort, skip });
    let menu = search("mod menu", Kind::Mod, Some(Loader::Fabric), Sort::Relevance, 0)?.into_iter().find(|x| x.name == "Mod Menu").unwrap();
    catalog::install(Source::Modrinth, &menu, &item, &job)?;
    let iris = search("iris", Kind::Mod, Some(Loader::Fabric), Sort::Relevance, 0)?.into_iter().find(|x| x.name.starts_with("Iris")).unwrap();
    assert!(catalog::install(Source::Modrinth, &iris, &item, &job)? >= 1);
    catalog::install(Source::Modrinth, &search("complementary", Kind::Shader, None, Sort::Downloads, 0)?[0], &item, &job)?;
    assert_eq!(search("", Kind::Mod, Some(Loader::Fabric), Sort::Downloads, PAGE)?.len(), PAGE);
    std::fs::write(item.folder().join("mods/meu.jar"), "own")?;
    std::fs::write(item.folder().join("options.txt"), "fov:1")?;

    let parts: Vec<String> = modpack::parts(&item).into_iter().filter(|x| x.usual).map(|x| x.name).collect();
    assert_eq!(parts, ["mods", "shaderpacks"]);
    let pack = paths::root().join("pacote.mrpack");
    let (linked, inside) = modpack::save(&item, "Pacote da Lua", "1.0.0", "Teste", &parts, &pack, &job)?;
    println!("{linked} files come from Modrinth, {inside} are inside");
    assert!(linked >= 4 && inside == 1);
    let again = modpack::install_file(&pack, None, &job)?;
    let mods = |x: &Installation| files::content(x).iter().map(files::Content::file_name).collect::<std::collections::BTreeSet<_>>();
    assert!(again.profile == profile && mods(&again) == mods(&item) && !again.folder().join("options.txt").exists());

    let found = search("simply optimized", Kind::Modpack, None, Sort::Relevance, 0)?;
    let ready = modpack::install(Source::Modrinth, &found[0], Some("1.20.1"), &job)?;
    assert!(ready.mod_count() > 3 && ready.picture().is_file());
    println!("PASS {} installs with {} mods", ready.name, ready.mod_count());
    Ok(())
}
