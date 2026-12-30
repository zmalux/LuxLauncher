//! Runs the official OptiFine installer. Nothing from OptiFine is distributed with the launcher.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

use zip::ZipArchive;

use super::http::{self, Hash};
use super::job::{Job, Result};
use super::{game, loaders, notes, paths};

/// Runs OptiFine's installer without its window. Its source is beside it.
const BRIDGE: &[u8] = include_bytes!("../../assets/LuxOptifineBridge.class");
const SITE: &str = "https://optifine.net/";

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub file: String,
    pub minecraft: String,
    pub edition: String,
    pub preview: bool,
}

impl Release {
    pub fn profile(&self) -> String {
        format!("{}-OptiFine_{}", self.minecraft, self.edition)
    }

    pub fn text(&self) -> String {
        format!("{}{}", self.edition.replace('_', " "), if self.preview { " (prévia)" } else { "" })
    }

    pub fn parse(name: &str) -> Result<Self> {
        Self::read(name).ok_or_else(|| "Use um arquivo OptiFine original, sem renomear, como OptiFine_1.20.1_HD_U_I6.jar.".into())
    }

    fn read(name: &str) -> Option<Self> {
        let rest = name.strip_prefix("preview_");
        let preview = rest.is_some();
        let (minecraft, edition) = rest.unwrap_or(name).strip_prefix("OptiFine_")?.strip_suffix(".jar")?.split_once('_')?;
        let numbers: Vec<&str> = minecraft.split('.').collect();
        let safe = matches!(numbers.len(), 2 | 3)
            && numbers.iter().all(|x| !x.is_empty() && x.bytes().all(|x| x.is_ascii_digit()))
            && edition.len() > 5
            && edition.starts_with("HD_U_")
            && edition.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'_');
        safe.then(|| Self { file: name.into(), minecraft: minecraft.into(), edition: edition.into(), preview })
    }
}

/// Every edition on the official site, the newest of each version first.
pub fn catalog() -> Result<Vec<Release>> {
    let releases = parse_catalog(&http::text(&format!("{SITE}downloads"))?);
    if releases.is_empty() { Err("O site do OptiFine não retornou versões.".into()) } else { Ok(releases) }
}

fn parse_catalog(page: &str) -> Vec<Release> {
    let mut found: Vec<Release> = Vec::new();
    for word in page.split(|x: char| !(x.is_ascii_alphanumeric() || matches!(x, '_' | '.'))) {
        if let Some(release) = Release::read(word)
            && !found.contains(&release)
        {
            found.push(release);
        }
    }
    found
}

fn download(release: &Release, target: &Path, job: &Job) -> Result<()> {
    let page = http::text(&format!("{SITE}adloadx?f={}", http::escape(&release.file)))?;
    let link = link_in(&page).ok_or("O download do OptiFine está indisponível no site oficial.")?;
    http::download(&format!("{SITE}{link}"), target, &Hash::Unknown, job, &|_, _| {})
}

fn link_in(page: &str) -> Option<String> {
    page.split("href=").skip(1).find_map(|x| {
        let quote = x.chars().next().filter(|x| matches!(x, '"' | '\''))?;
        let link = x[1..].split(quote).next()?;
        (link.starts_with("downloadx?") || link.starts_with("download?")).then(|| notes::decode(link))
    })
}

fn validate(installer: &Path, minecraft: &str) -> Result<()> {
    if Release::parse(&paths::name_of(installer))?.minecraft != minecraft {
        return Err(format!("O OptiFine não corresponde à versão {minecraft}.").into());
    }
    let zip = ZipArchive::new(BufReader::new(File::open(installer)?)).map_err(|_| "O site do OptiFine não devolveu o instalador. Tente de novo.")?;
    if zip.index_for_name("optifine/Installer.class").is_none() {
        return Err("O arquivo não contém o instalador do OptiFine.".into());
    }
    Ok(())
}

/// Installs from the official site, or from a file the player already has.
pub fn install(release: &Release, local: Option<&Path>, job: &Job) -> Result<String> {
    let profile = release.profile();
    if paths::version_file(&profile, "json").is_file() {
        return Ok(profile);
    }
    let staging = paths::Staging::new()?;
    let installer = staging.join(&release.file);
    job.say("Baixando OptiFine do site oficial...");
    match local {
        Some(local) => drop(fs::copy(local, &installer)?),
        None => download(release, &installer, job)?,
    }
    validate(&installer, &release.minecraft)?;
    let java = game::java(&game::install(&release.minecraft, job)?)?;

    job.say("Instalando OptiFine...");
    let vanilla = staging.join("versions").join(&release.minecraft);
    fs::create_dir_all(&vanilla)?;
    for extension in ["jar", "json"] {
        fs::copy(paths::version_file(&release.minecraft, extension), vanilla.join(format!("{}.{extension}", release.minecraft)))?;
    }
    fs::write(staging.join("launcher_profiles.json"), r#"{"profiles":{}}"#)?;
    fs::write(staging.join("LuxOptifineBridge.class"), BRIDGE)?;
    let folder = staging.to_string_lossy();
    let classpath = format!("{folder}{}{}", if cfg!(windows) { ';' } else { ':' }, installer.display());
    let (code, _) = game::run_java(&java, &staging, &["-Djava.awt.headless=true", "-cp", &classpath, "LuxOptifineBridge", &folder], job)?;
    if code != 0 {
        return Err("O instalador do OptiFine não concluiu esta versão. Tente outra edição.".into());
    }

    let created = staging.join("versions").join(&profile);
    let json: serde_json::Value = serde_json::from_slice(&fs::read(created.join(format!("{profile}.json")))?)?;
    if json["id"] != profile.as_str() {
        return Err("O instalador gerou um perfil inesperado.".into());
    }
    copy_libraries(&staging.join("libraries"))?;
    let target = paths::versions().join(&profile);
    paths::delete_quietly(&target);
    paths::move_folder(&created, &target)?;
    Ok(profile)
}

fn copy_libraries(from: &Path) -> Result<()> {
    let files: Vec<_> = paths::walk(from).into_iter().filter(|x| x.extension().is_some_and(|x| x == "jar")).collect();
    if files.is_empty() {
        return Err("O instalador não gerou as bibliotecas necessárias.".into());
    }
    for file in files {
        if ZipArchive::new(BufReader::new(File::open(&file)?))?.is_empty() {
            return Err("Biblioteca do OptiFine vazia.".into());
        }
        let target = paths::libraries().join(file.strip_prefix(from).unwrap_or(&file));
        if !target.exists() {
            paths::parent(&target)?;
            fs::copy(&file, &target)?;
        } else if !loaders::same_file(&file, &target)? {
            return Err("Já existe uma biblioteca diferente desta edição. Escolha outra edição do OptiFine.".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_original_files_are_taken() {
        let release = Release::parse("preview_OptiFine_1.21.4_HD_U_J3_pre13.jar").unwrap();
        assert_eq!((release.profile().as_str(), release.text().as_str()), ("1.21.4-OptiFine_HD_U_J3_pre13", "HD U J3 pre13 (prévia)"));
        for name in ["OptiFine.jar", "OptiFine_1.20.1_HD_U_I6 (1).jar", "OptiFine_1.20.1_HD_U_../x.jar", "OptiFine_1_HD_U_I6.jar"] {
            assert!(Release::parse(name).is_err(), "{name}");
        }
        let page = "<a href='http://optifine.net/adloadx?f=OptiFine_1.20.1_HD_U_I6.jar'>OptiFine_1.20.1_HD_U_I6.jar</a> f=preview_OptiFine_1.8.9_HD_U_M6_pre2.jar&x";
        assert_eq!(parse_catalog(page).len(), 2);
        assert_eq!(link_in("<a href='downloads'><a href='downloadx?f=a.jar&amp;x=1'>").unwrap(), "downloadx?f=a.jar&x=1");
    }
}
