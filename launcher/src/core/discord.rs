//! Shows Minecraft on the player's Discord profile while a game is open. Stays quiet when Discord is closed.

use std::io::{self, Read, Write};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::installation::{Installation, Loader};
use super::{lock, settings};

/// Public ID of the Minecraft application on Discord, so profiles show the game itself with its own icon.
const APPLICATION: &str = "356875570916753438";

#[derive(Default)]
struct State {
    /// What the profile shows. Nothing until a game is really open.
    activity: Value,
    user: Option<String>,
}

static STATE: Mutex<State> = Mutex::new(State { activity: Value::Null, user: None });

fn wake() -> &'static OnceLock<Sender<()>> {
    static WAKE: OnceLock<Sender<()>> = OnceLock::new();
    &WAKE
}

/// Starts talking to Discord. `changed` runs when it connects or leaves.
pub fn start(changed: impl Fn() + Send + 'static) {
    let (sender, receiver) = channel();
    if wake().set(sender).is_ok() {
        let _ = std::thread::Builder::new().stack_size(256 << 10).spawn(move || run(&receiver, &changed));
    }
}

/// Applies the setting or the game that is open now.
pub fn refresh() {
    if let Some(wake) = wake().get() {
        let _ = wake.send(());
    }
}

/// Who is connected, for Ajustes.
pub fn user() -> Option<String> {
    lock(&STATE).user.clone()
}

pub fn show(item: Option<&Installation>) {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |x| x.as_millis() as u64);
    lock(&STATE).activity = item.map_or(Value::Null, |x| activity(x, since));
    refresh();
}

fn activity(item: &Installation, since: u64) -> Value {
    let state = match item.loader {
        Loader::Rust => "Em Rust".into(),
        Loader::Vanilla => item.channel_text().into(),
        loader => match item.mod_count() {
            0 => loader.name().into(),
            1 => format!("{}, 1 mod", loader.name()),
            count => format!("{}, {count} mods", loader.name()),
        },
    };
    json!({"details": format!("Minecraft {}", item.minecraft), "state": state, "timestamps": {"start": since}})
}

fn run(wake: &Receiver<()>, changed: &dyn Fn()) {
    loop {
        if settings::get().discord_presence
            && let Some(mut pipe) = connect()
        {
            let _ = talk(&mut pipe, wake, changed);
            if lock(&STATE).user.take().is_some() {
                changed();
            }
        }
        // Discord may open later than the launcher.
        if wake.recv_timeout(Duration::from_secs(20)) == Err(RecvTimeoutError::Disconnected) {
            return;
        }
    }
}

#[cfg(windows)]
fn connect() -> Option<impl Read + Write> {
    (0..10).find_map(|x| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{x}")).ok())
}

#[cfg(unix)]
fn connect() -> Option<impl Read + Write> {
    let folder = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    (0..10).find_map(|x| std::os::unix::net::UnixStream::connect(format!("{folder}/discord-ipc-{x}")).ok())
}

const HANDSHAKE: u32 = 0;
const FRAME: u32 = 1;
const CLOSE: u32 = 2;
const PING: u32 = 3;
const PONG: u32 = 4;

/// Says what the profile shows until the player turns it off or Discord closes.
fn talk(pipe: &mut (impl Read + Write), wake: &Receiver<()>, changed: &dyn Fn()) -> io::Result<()> {
    write(pipe, HANDSHAKE, &json!({"v": 1, "client_id": APPLICATION}))?;
    let ready = answer(pipe, |x| x["evt"] == "READY")?;
    lock(&STATE).user = Some(ready["data"]["user"]["username"].as_str().unwrap_or("Discord").into());
    changed();
    let mut shown = Value::Null;
    loop {
        if !settings::get().discord_presence {
            if !shown.is_null() {
                say(pipe, &Value::Null)?;
            }
            return write(pipe, CLOSE, &json!({}));
        }
        let wanted = lock(&STATE).activity.clone();
        if wanted != shown {
            say(pipe, &wanted)?;
            shown = wanted;
        }
        match wake.recv_timeout(Duration::from_secs(30)) {
            Ok(()) => {}
            // Discord answers this one, so its silence shows that it closed.
            Err(RecvTimeoutError::Timeout) => {
                write(pipe, PING, &json!({}))?;
                while read(pipe)?.0 != PONG {}
            }
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        }
    }
}

fn say(pipe: &mut (impl Read + Write), activity: &Value) -> io::Result<()> {
    static NEXT: Mutex<u32> = Mutex::new(0);
    let nonce = {
        let mut next = lock(&NEXT);
        *next += 1;
        next.to_string()
    };
    write(pipe, FRAME, &json!({"cmd": "SET_ACTIVITY", "nonce": nonce, "args": {"pid": std::process::id(), "activity": activity}}))?;
    answer(pipe, |x| x["nonce"] == nonce.as_str())?;
    Ok(())
}

fn answer(pipe: &mut (impl Read + Write), wanted: impl Fn(&Value) -> bool) -> io::Result<Value> {
    loop {
        match read(pipe)? {
            (FRAME, value) if wanted(&value) => return Ok(value),
            (PING, value) => write(pipe, PONG, &value)?,
            (CLOSE, _) => return Err(io::ErrorKind::ConnectionAborted.into()),
            _ => {}
        }
    }
}

fn write(pipe: &mut impl Write, kind: u32, value: &Value) -> io::Result<()> {
    let text = value.to_string();
    let mut frame = [kind.to_le_bytes(), (text.len() as u32).to_le_bytes()].concat();
    frame.extend(text.bytes());
    pipe.write_all(&frame)
}

fn read(pipe: &mut impl Read) -> io::Result<(u32, Value)> {
    let mut head = [0; 8];
    pipe.read_exact(&mut head)?;
    let number = |at: usize| u32::from_le_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    if number(4) > 1 << 20 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut text = vec![0; number(4) as usize];
    pipe.read_exact(&mut text)?;
    Ok((number(0), serde_json::from_slice(&text).unwrap_or(Value::Null)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_game_and_its_version() {
        let item = |loader| Installation { id: "none".into(), minecraft: "1.16.5".into(), loader, ..Default::default() };
        assert_eq!(activity(&item(Loader::Rust), 5), json!({"details": "Minecraft 1.16.5", "state": "Em Rust", "timestamps": {"start": 5}}));
        assert_eq!(activity(&item(Loader::Vanilla), 5)["state"], "Vanilla");
        assert_eq!(activity(&item(Loader::Fabric), 5)["state"], "Fabric");
    }

    #[test]
    fn a_frame_is_read_as_it_was_written() {
        let mut pipe = Vec::new();
        write(&mut pipe, FRAME, &json!({"evt": "READY", "olá": 1})).unwrap();
        assert_eq!(read(&mut pipe.as_slice()).unwrap(), (FRAME, json!({"evt": "READY", "olá": 1})));
        assert!(read(&mut &pipe[..9]).is_err());
    }
}
