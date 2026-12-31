//! Who plays: the Microsoft accounts and the offline nick.

use std::cell::RefCell;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;

use slint::{ComponentHandle, Image};

use super::{changed, on_screen, rows, shell, work};
use crate::core::job::{Error, Kind, Result};
use crate::core::{account, lock, settings, skin};
use crate::{AccountRow, Accounts, Dialog, Main};

/// The window where the player signs in is another program, so its browser leaves the memory when it closes.
static SIGNING_IN: Mutex<Option<Child>> = Mutex::new(None);

thread_local! {
    static FACE: RefCell<Option<String>> = const { RefCell::new(None) };
}

pub fn begin(window: &Main) {
    let accounts = window.global::<Accounts>();
    accounts.on_open(|| {
        let Some(window) = super::window() else { return };
        let accounts = window.global::<Accounts>();
        accounts.set_nickname(settings::get().nickname.into());
        accounts.set_status("".into());
        shell::open_dialog(&window, Dialog::Accounts);
    });
    accounts.on_select(|id| {
        account::select(Some(&id));
        close();
    });
    accounts.on_sign_out(|id| {
        if let Err(error) = account::sign_out(&id) {
            say(&error.text);
        }
        changed();
    });
    accounts.on_play_offline(|| {
        let Some(window) = super::window() else { return };
        let name = window.global::<Accounts>().get_nickname().trim().to_string();
        if account::is_valid_nickname(&name) {
            settings::change(|x| (x.nickname, x.account_id) = (name, None));
            close();
        } else {
            say("O nick precisa ter de 3 a 16 letras sem acento, números ou _.");
        }
    });
    accounts.on_sign_in(|| {
        let Some(window) = super::window() else { return };
        window.global::<Accounts>().set_signing_in(true);
        say("Continue na janela da Microsoft...");
        work(|| {
            let result = ask().and_then(|code| account::sign_in(&code));
            on_screen(|window| window.global::<Accounts>().set_signing_in(false));
            match result {
                Ok(account) => {
                    shell::notify(&format!("Boas-vindas, {}!", account.name));
                    changed();
                    on_screen(shell::close_dialog);
                }
                Err(error) => say(&error.text),
            }
        });
    });
}

fn close() {
    changed();
    if let Some(window) = super::window() {
        shell::close_dialog(&window);
    }
}

fn say(text: &str) {
    let text = text.to_string();
    on_screen(move |window| window.global::<Accounts>().set_status(text.into()));
}

/// Opens Microsoft's page in its own window and waits for the code it gives at the end.
fn ask() -> Result<String> {
    let cancelled = || Error { kind: Kind::Cancelled, text: "Entrada cancelada.".into() };
    let mut command = Command::new(std::env::current_exe()?);
    let mut child = command.arg("--sign-in").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let output = child.stdout.take();
    *lock(&SIGNING_IN) = Some(child);
    let said = output.map(std::io::read_to_string).transpose()?.unwrap_or_default();
    let code = lock(&SIGNING_IN).take().and_then(|mut x| x.wait().ok()).and_then(|x| x.code());
    let said = said.trim();
    if code == Some(3) {
        return Err(format!("A janela da Microsoft não abriu. Instale o Microsoft Edge WebView2 e tente de novo. ({said})").into());
    }
    account::code_in(said).ok_or_else(cancelled)?
}

/// The player closed the dialog: nobody waits for the sign-in anymore.
pub fn left() {
    if let Some(child) = &mut *lock(&SIGNING_IN) {
        let _ = child.kill();
    }
}

pub fn refresh(window: &Main) {
    let accounts = window.global::<Accounts>();
    let current = account::current();
    accounts.set_name(account::player_name().into());
    accounts.set_kind(if current.is_some() { "Conta Microsoft" } else { "Offline" }.into());
    accounts.set_rows(rows(account::all().into_iter().map(|x| AccountRow { current: current.as_ref().is_some_and(|y| y.id == x.id), id: x.id.into(), name: x.name.into() })));

    let skin = current.and_then(|x| x.skin);
    if FACE.with_borrow(|x| *x == skin) {
        return;
    }
    FACE.set(skin.clone());
    accounts.set_has_face(false);
    let Some(url) = skin else { return };
    work(move || {
        let Some(picture) = skin::download(&url) else { return };
        let face = super::pictures::pixels(&skin::face(&picture).into());
        on_screen(move |window| {
            if FACE.with_borrow(|x| x.as_ref() == Some(&url)) {
                let accounts = window.global::<Accounts>();
                accounts.set_face(Image::from_rgba8(face));
                accounts.set_has_face(true);
            }
        });
    });
}
