//! Downloads, always over HTTPS and checked against the hash the server publishes.

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::Value;
use sha1::Digest;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use super::job::{Error, Job, Kind, Result};
use super::{NAME, REPOSITORY, VERSION, paths};

pub fn agent() -> &'static Agent {
    static AGENT: OnceLock<Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        Agent::config_builder()
            .user_agent(format!("{NAME}/{VERSION} (+{REPOSITORY})"))
            .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build())
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(60)))
            .max_idle_connections_per_host(24)
            .build()
            .new_agent()
    })
}

impl From<ureq::Error> for Error {
    fn from(error: ureq::Error) -> Self {
        match error {
            ureq::Error::StatusCode(code) => Self {
                kind: Kind::Status(code),
                text: format!("O servidor respondeu com erro {code}. Tente de novo daqui a pouco."),
            },
            other => {
                eprintln!("{other}");
                Self { kind: Kind::Offline, text: "A conexão falhou. Confira sua internet e tente de novo.".into() }
            }
        }
    }
}

fn read(response: ureq::http::Response<ureq::Body>) -> Result<Vec<u8>> {
    Ok(response.into_body().into_with_config().limit(256 << 20).read_to_vec()?)
}

pub fn bytes(url: &str) -> Result<Vec<u8>> {
    check(url)?;
    read(agent().get(url).config().timeout_global(Some(Duration::from_secs(60))).build().call()?)
}

pub fn text(url: &str) -> Result<String> {
    Ok(String::from_utf8_lossy(&bytes(url)?).into_owned())
}

pub fn json(url: &str) -> Result<Value> {
    Ok(serde_json::from_slice(&bytes(url)?)?)
}

/// The answer's code and body, whatever the code is.
pub fn answer(request: ureq::http::Request<Vec<u8>>) -> Result<(u16, Value)> {
    let request = agent()
        .configure_request(request)
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .build();
    let response = agent().run(request)?;
    let code = response.status().as_u16();
    Ok((code, serde_json::from_slice(&read(response)?).unwrap_or(Value::Null)))
}

pub fn request(method: &str, url: &str) -> ureq::http::request::Builder {
    ureq::http::Request::builder().method(method).uri(url).header("Accept", "application/json")
}

pub fn build(builder: ureq::http::request::Builder, body: Vec<u8>) -> Result<ureq::http::Request<Vec<u8>>> {
    builder.body(body).map_err(|x| x.to_string().into())
}

/// The answer to a JSON body. A code that is not a success is an error.
pub fn post_json(url: &str, body: &Value) -> Result<Value> {
    let request = build(request("POST", url).header("Content-Type", "application/json"), serde_json::to_vec(body)?)?;
    success(answer(request)?)
}

pub fn success((code, body): (u16, Value)) -> Result<Value> {
    if (200..300).contains(&code) { Ok(body) } else { Err(ureq::Error::StatusCode(code).into()) }
}

fn check(url: &str) -> Result<()> {
    if url.starts_with("https://") { Ok(()) } else { Err("O endereço do download não é seguro.".into()) }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Hash {
    #[default]
    Unknown,
    Sha1(String),
    Sha256(String),
    Sha512(String),
}

impl Hash {
    pub fn sha1(value: &Value) -> Self {
        value.as_str().filter(|x| !x.is_empty()).map_or(Self::Unknown, |x| Self::Sha1(x.into()))
    }

    pub fn matches(&self, path: &Path) -> Result<bool> {
        Ok(match self {
            Self::Unknown => true,
            Self::Sha1(wanted) => digest::<sha1::Sha1>(path)?.eq_ignore_ascii_case(wanted),
            Self::Sha256(wanted) => digest::<sha2::Sha256>(path)?.eq_ignore_ascii_case(wanted),
            Self::Sha512(wanted) => digest::<sha2::Sha512>(path)?.eq_ignore_ascii_case(wanted),
        })
    }
}

pub fn digest<D: Digest>(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = D::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
    }
    Ok(hex(&hash.finalize()))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|x| format!("{x:02x}")).collect()
}

/// Downloads one file. `progress` hears how many bytes came and how many are expected, when the server says.
pub fn download(url: &str, target: &Path, hash: &Hash, job: &Job, progress: &(dyn Fn(u64, Option<u64>) + Sync)) -> Result<()> {
    check(url)?;
    paths::parent(target)?;
    for attempt in 1.. {
        job.check()?;
        match attempt_download(url, target, hash, job, progress) {
            // A lost connection or a busy server may work the next time; a missing file will not.
            Err(error) if attempt < 4 && matches!(error.kind, Kind::Offline | Kind::Status(500..)) => {
                std::thread::sleep(Duration::from_millis(attempt * 1200));
            }
            result => return result,
        }
    }
    unreachable!()
}

fn attempt_download(url: &str, target: &Path, hash: &Hash, job: &Job, progress: &(dyn Fn(u64, Option<u64>) + Sync)) -> Result<()> {
    let temporary = paths::with_suffix(target, ".download");
    let result = (|| {
        let response = agent().get(url).call()?;
        let size = response.body().content_length();
        let mut input = response.into_body().into_with_config().limit(u64::MAX).reader();
        let mut output = File::create(&temporary)?;
        let mut buffer = vec![0; 1 << 16];
        let mut total = 0;
        loop {
            job.check()?;
            let count = input.read(&mut buffer).map_err(|_| Error { kind: Kind::Offline, text: "A conexão caiu durante o download. Tente de novo.".into() })?;
            if count == 0 {
                break;
            }
            output.write_all(&buffer[..count])?;
            total += count as u64;
            progress(total, size);
        }
        drop(output);
        if !hash.matches(&temporary)? {
            return Err("O download chegou corrompido. Tente novamente.".into());
        }
        fs::rename(&temporary, target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

/// Downloads one file and shows it as the whole task.
pub fn fetch(url: &str, target: &Path, hash: &Hash, job: &Job, text: &str) -> Result<()> {
    job.say(text);
    download(url, target, hash, job, &|done, size| {
        if let Some(size) = size.filter(|x| *x > 0) {
            job.show(text, done as f64 / size as f64);
        }
    })
}

#[derive(Clone, Debug, Default)]
pub struct Item {
    pub url: String,
    pub target: std::path::PathBuf,
    pub hash: Hash,
    pub size: u64,
}

/// Downloads many files at once. `text` says what they are, before "3 de 10 arquivos".
pub fn download_all(items: &[Item], job: &Job, text: &str) -> Result<()> {
    if items.is_empty() {
        return Ok(());
    }
    let total: u64 = items.iter().map(|x| x.size).sum();
    let (next, done, bytes, shown) = (AtomicUsize::new(0), AtomicUsize::new(0), AtomicU64::new(0), AtomicU64::new(0));
    let start = std::time::Instant::now();
    let failure = std::sync::Mutex::new(None);
    let show = |force: bool| {
        let now = start.elapsed().as_millis() as u64;
        if !force && now < shown.load(Ordering::Relaxed) + 80 {
            return;
        }
        shown.store(now, Ordering::Relaxed);
        let count = done.load(Ordering::Relaxed);
        let part = if total > 0 { bytes.load(Ordering::Relaxed) as f64 / total as f64 } else { count as f64 / items.len() as f64 };
        job.show(&format!("{text}: {count} de {} arquivos", items.len()), part);
    };
    show(true);
    std::thread::scope(|scope| {
        for _ in 0..items.len().min(16) {
            // The threads only wait for the network, so they need little memory.
            let _ = std::thread::Builder::new().stack_size(512 << 10).spawn_scoped(scope, || {
                while let Some(item) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if super::lock(&failure).is_some() {
                        return;
                    }
                    let counted = AtomicU64::new(0);
                    let result = download(&item.url, &item.target, &item.hash, job, &|now, _| {
                        let before = counted.swap(now, Ordering::Relaxed);
                        bytes.fetch_add(now.wrapping_sub(before), Ordering::Relaxed);
                        show(false);
                    });
                    match result {
                        Ok(()) => {
                            done.fetch_add(1, Ordering::Relaxed);
                            show(false);
                        }
                        Err(error) => {
                            super::lock(&failure).get_or_insert(error);
                            return;
                        }
                    }
                }
            });
        }
    });
    match failure.into_inner().unwrap_or_else(|x| x.into_inner()) {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

pub fn escape(text: &str) -> String {
    text.bytes()
        .map(|x| match x {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (x as char).to_string(),
            _ => format!("%{x:02X}"),
        })
        .collect()
}

pub fn form(fields: &[(&str, &str)]) -> String {
    fields.iter().map(|(name, value)| format!("{name}={}", escape(value))).collect::<Vec<_>>().join("&")
}
