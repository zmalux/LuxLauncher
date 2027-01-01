//! Microsoft accounts: several can stay signed in and one of them plays.
//!
//! The file is the one the launcher kept before it was in Rust, so nobody has to sign in again.

use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use super::job::{Error, Kind, Result};
use super::{http, lock, paths, settings};

const CLIENT: &str = "00000000402b5328";
const SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";
/// Where Microsoft sends the browser when the player finishes.
pub const REDIRECT: &str = "https://login.live.com/oauth20_desktop.srf";
const TOKEN: &str = "https://login.live.com/oauth20_token.srf";
const SERVICES: &str = "https://api.minecraftservices.com";

/// Who plays: an account, or only a nickname.
#[derive(Clone, Debug, Default)]
pub struct Session {
    pub name: String,
    pub id: String,
    pub token: String,
    pub xuid: String,
}

impl Session {
    pub fn offline(name: &str) -> Self {
        Self { name: name.into(), id: "00000000000000000000000000000000".into(), token: "access_token".into(), xuid: String::new() }
    }

    pub fn is_online(&self) -> bool {
        self.token != "access_token"
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub skin: Option<String>,
    pub slim: bool,
}

// The file

fn path() -> std::path::PathBuf {
    paths::root().join("accounts.protected")
}

fn stored() -> &'static Mutex<Map<String, Value>> {
    static ACCOUNTS: OnceLock<Mutex<Map<String, Value>>> = OnceLock::new();
    ACCOUNTS.get_or_init(|| Mutex::new(load()))
}

/// Another user's or another PC's file can't be read: the player signs in again.
fn load() -> Map<String, Value> {
    let clear = std::fs::read(path()).ok().and_then(|x| crate::system::unprotect(&x));
    clear.and_then(|x| serde_json::from_slice(&x).ok()).unwrap_or_default()
}

fn save(accounts: &Map<String, Value>) -> Result<()> {
    let hidden = crate::system::protect(&serde_json::to_vec(accounts)?).ok_or("O Windows não conseguiu guardar a conta com segurança.")?;
    paths::write_atomically(&path(), hidden)
}

/// Reads the file again, after another program or an import wrote it.
pub fn reload() {
    *lock(stored()) = load();
}

fn describe(id: &str, saved: &Value) -> Option<Account> {
    let profile = &saved["JEProfile"];
    let name = profile["name"].as_str().filter(|x| !x.is_empty())?;
    let skins = profile["skins"].as_array().map_or(&[][..], |x| x);
    let skin = skins.iter().find(|x| x["state"] == "ACTIVE").or(skins.first());
    Some(Account {
        id: id.into(),
        name: name.into(),
        skin: skin.and_then(|x| x["url"].as_str()).map(|x| x.replacen("http://", "https://", 1)),
        slim: skin.and_then(|x| x["variant"].as_str()).is_some_and(|x| x.eq_ignore_ascii_case("slim")),
    })
}

pub fn all() -> Vec<Account> {
    lock(stored()).iter().filter_map(|(id, saved)| describe(id, saved)).collect()
}

pub fn current() -> Option<Account> {
    let id = settings::get().account_id?;
    all().into_iter().find(|x| x.id == id)
}

pub fn player_name() -> String {
    current().map_or_else(|| settings::get().nickname, |x| x.name)
}

pub fn select(id: Option<&str>) {
    settings::change(|x| x.account_id = id.map(Into::into));
}

pub fn sign_out(id: &str) -> Result<()> {
    {
        let mut accounts = lock(stored());
        accounts.shift_remove(id);
        save(&accounts)?;
    }
    if settings::get().account_id.as_deref() == Some(id) {
        select(all().first().map(|x| x.id.as_str()));
    }
    Ok(())
}

pub fn is_valid_nickname(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.bytes().all(|x| x.is_ascii_alphanumeric() || x == b'_')
}

// Signing in

/// The page where the player signs in. It always offers the account picker, so a second account can be added.
pub fn sign_in_page() -> String {
    let fields = [("client_id", CLIENT), ("scope", SCOPE), ("response_type", "code"), ("response_mode", "query"), ("redirect_uri", REDIRECT), ("prompt", "select_account")];
    format!("https://login.live.com/oauth20_authorize.srf?{}", http::form(&fields))
}

/// What an address of the browser says about the sign-in. Nothing while the player is still on it.
pub fn code_in(address: &str) -> Option<Result<String>> {
    let query = address.strip_prefix(REDIRECT)?.trim_start_matches(['?', '#']);
    let field = |name: &str| query.split(['&', '#']).find_map(|x| x.strip_prefix(name)?.strip_prefix('=')).map(unescape);
    if let Some(code) = field("code") {
        return Some(Ok(code));
    }
    Some(Err(match field("error").as_deref() {
        Some("access_denied") | None => Error { kind: Kind::Cancelled, text: "Entrada cancelada.".into() },
        Some(error) => format!("A Microsoft recusou a entrada: {}", field("error_description").unwrap_or_else(|| error.into())).into(),
    }))
}

fn unescape(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(byte) = rest.next() {
        match byte {
            b'+' => bytes.push(b' '),
            b'%' => {
                let pair: Vec<u8> = rest.by_ref().take(2).collect();
                bytes.extend(std::str::from_utf8(&pair).ok().and_then(|x| u8::from_str_radix(x, 16).ok()));
            }
            x => bytes.push(x),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Finishes a sign-in with the code the browser brought, and keeps the account.
pub fn sign_in(code: &str) -> Result<Account> {
    let tokens = microsoft(&[("grant_type", "authorization_code"), ("code", code)])?;
    let (id, saved) = enter(tokens)?;
    let account = describe(&id, &saved).ok_or("A conta entrou, mas não foi possível salvá-la.")?;
    keep(&id, saved)?;
    select(Some(&id));
    Ok(account)
}

fn keep(id: &str, saved: Value) -> Result<()> {
    let mut accounts = lock(stored());
    accounts.insert(id.into(), saved);
    save(&accounts)
}

fn microsoft(fields: &[(&str, &str)]) -> Result<Value> {
    let fields: Vec<_> = [("client_id", CLIENT), ("scope", SCOPE), ("redirect_uri", REDIRECT)].iter().chain(fields).copied().collect();
    let request = http::request("POST", TOKEN).header("Content-Type", "application/x-www-form-urlencoded");
    let (code, mut answer) = http::answer(http::build(request, http::form(&fields).into_bytes())?)?;
    if code != 200 {
        return Err(match answer["error"].as_str() {
            Some("invalid_grant") => "A Microsoft pediu para você entrar de novo nesta conta.".into(),
            _ => format!("A Microsoft recusou a entrada (erro {code}).").into(),
        });
    }
    let seconds = answer["expires_in"].as_i64().unwrap_or(3600);
    answer["expires_on"] = after(seconds).into();
    Ok(answer)
}

/// From a Microsoft token to the game's: Xbox, then its permission for Minecraft, then Minecraft itself.
fn enter(tokens: Value) -> Result<(String, Value)> {
    let ticket = tokens["access_token"].as_str().ok_or("A Microsoft não devolveu a conta.")?;
    let user = xbox(
        "https://user.auth.xboxlive.com/user/authenticate",
        "0",
        &json!({"RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT", "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": ticket}}),
    )?;
    let allowed = xbox(
        "https://xsts.auth.xboxlive.com/xsts/authorize",
        "1",
        &json!({"RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT", "Properties": {"SandboxId": "RETAIL", "UserTokens": [user["Token"]]}}),
    )?;
    let identity = format!("XBL3.0 x={};{}", allowed["DisplayClaims"]["xui"][0]["uhs"].as_str().unwrap_or_default(), allowed["Token"].as_str().unwrap_or_default());
    let request = http::request("POST", &format!("{SERVICES}/authentication/login_with_xbox")).header("Content-Type", "application/json");
    let mut game = minecraft(http::answer(http::build(request, serde_json::to_vec(&json!({ "identityToken": identity }))?)?)?)?;
    game["expires_on"] = after(game["expires_in"].as_i64().unwrap_or(86400)).into();
    let mut profile = profile(game["access_token"].as_str().unwrap_or_default())?;
    profile["lastRefreshedAt"] = after(0).into();
    let id = profile["id"].as_str().ok_or("O Minecraft não devolveu o seu perfil.")?.to_string();
    Ok((id, json!({"MicrosoftOAuth": tokens, "XboxTokens": {"userToken": user, "xstsToken": allowed}, "JEToken": game, "JEProfile": profile, "lastAccess": after(0)})))
}

fn profile(token: &str) -> Result<Value> {
    minecraft(http::answer(http::build(http::request("GET", &format!("{SERVICES}/minecraft/profile")).header("Authorization", format!("Bearer {token}")), Vec::new())?)?)
}

fn xbox(url: &str, version: &str, body: &Value) -> Result<Value> {
    let request = http::request("POST", url).header("Content-Type", "application/json").header("x-xbl-contract-version", version);
    let (code, answer) = http::answer(http::build(request, serde_json::to_vec(body)?)?)?;
    if code == 200 {
        return Ok(answer);
    }
    Err(match answer["XErr"].as_u64() {
        Some(2148916233) => "Esta conta Microsoft ainda não tem um perfil do Xbox. Crie um em xbox.com e entre de novo.".into(),
        Some(2148916235) => "O Xbox não está disponível no país desta conta.".into(),
        Some(2148916236 | 2148916237) => "Esta conta precisa confirmar a idade em xbox.com antes de jogar.".into(),
        Some(2148916238) => "Esta conta é de uma criança e precisa estar em uma família da Microsoft para jogar.".into(),
        _ => format!("O Xbox recusou a entrada (erro {code}). Tente de novo daqui a pouco.").into(),
    })
}

fn minecraft((code, answer): (u16, Value)) -> Result<Value> {
    match code {
        200..300 => Ok(answer),
        404 => Err("Esta conta não tem um perfil do Minecraft: Java Edition. Confira se o jogo foi comprado nela e se o nome de jogador já foi criado em minecraft.net.".into()),
        429 => Err("Muitas tentativas seguidas. Espere alguns minutos e tente de novo.".into()),
        _ => Err(format!("O serviço do Minecraft recusou a entrada: {}", answer["errorMessage"].as_str().or(answer["error"].as_str()).unwrap_or(&format!("erro {code}"))).into()),
    }
}

fn after(seconds: i64) -> String {
    (OffsetDateTime::now_utc() + time::Duration::seconds(seconds)).format(&Rfc3339).unwrap_or_default()
}

/// Renews the chosen account's session. Nothing means that the offline nickname plays.
pub fn renew() -> Result<Option<Session>> {
    settings::get().account_id.map(|id| renew_one(&id)).transpose()
}

/// Renews the session of any saved account, chosen or not.
pub fn renew_one(id: &str) -> Result<Session> {
    let saved = lock(stored()).get(id).cloned().filter(|x| describe(id, x).is_some()).ok_or("Esta conta não está mais salva. Entre com ela de novo.")?;
    // A game session lasts a day. While it does, playing needs neither the wait nor the internet.
    if lasts(&saved["JEToken"], 2 * 3600) {
        return Ok(session(id, &saved));
    }
    let refresh = saved["MicrosoftOAuth"]["refresh_token"].as_str().ok_or("Entre de novo nesta conta.")?;
    let mut tokens = microsoft(&[("grant_type", "refresh_token"), ("refresh_token", refresh)])?;
    // Microsoft only sends another one when it wants it changed.
    if tokens["refresh_token"].is_null() {
        tokens["refresh_token"] = refresh.into();
    }
    let (found, saved) = enter(tokens)?;
    keep(&found, saved.clone())?;
    Ok(session(&found, &saved))
}

/// Reads the name and skin again, after the player changed them.
pub fn refresh_profile() -> Result<()> {
    let Some(session) = renew()? else { return Ok(()) };
    let mut fresh = profile(&session.token)?;
    fresh["lastRefreshedAt"] = after(0).into();
    let mut accounts = lock(stored());
    if let Some(saved) = accounts.get_mut(&session.id) {
        saved["JEProfile"] = fresh;
    }
    save(&accounts)
}

fn session(id: &str, saved: &Value) -> Session {
    let token = saved["JEToken"]["access_token"].as_str().unwrap_or_default();
    Session { name: saved["JEProfile"]["name"].as_str().unwrap_or_default().into(), id: id.into(), token: token.into(), xuid: claims(token)["xuid"].as_str().unwrap_or_default().into() }
}

/// Whether the game's token still works for this long. The token says it itself.
fn lasts(token: &Value, seconds: u64) -> bool {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |x| x.as_secs());
    token["access_token"].as_str().and_then(|x| claims(x)["exp"].as_u64()).is_some_and(|x| x > now + seconds)
}

/// What a web token says about its owner.
fn claims(token: &str) -> Value {
    let Some(middle) = token.split('.').nth(1) else { return Value::Null };
    let (mut bytes, mut kept, mut bits) = (Vec::new(), 0u32, 0);
    for letter in middle.bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => continue,
        };
        kept = (kept << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((kept >> bits) as u8);
            kept &= (1 << bits) - 1;
        }
    }
    serde_json::from_slice(&bytes).unwrap_or(Value::Null)
}

/// Whether the answer of the shop has Java Edition in it.
pub fn owns(shop: &Value) -> bool {
    shop["items"].as_array().is_some_and(|x| x.iter().any(|x| matches!(x["name"].as_str(), Some("game_minecraft" | "product_minecraft"))))
}

pub fn shop(session: &Session) -> Result<Value> {
    http::success(http::answer(http::build(http::request("GET", &format!("{SERVICES}/entitlements/mcstore")).header("Authorization", format!("Bearer {}", session.token)), Vec::new())?)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_brings_the_code() {
        assert!(code_in("https://login.live.com/oauth20_authorize.srf?x=1").is_none());
        assert_eq!(code_in(&format!("{REDIRECT}?code=M.C5%2ba&lc=1046")).unwrap().unwrap(), "M.C5+a");
        assert_eq!(code_in(&format!("{REDIRECT}?error=access_denied&error_description=no")).unwrap().unwrap_err().kind, Kind::Cancelled);
        assert!(code_in(&format!("{REDIRECT}?error=server_error&error_description=The+server")).unwrap().unwrap_err().text.ends_with("The server"));
        assert!(sign_in_page().contains("prompt=select_account") && sign_in_page().contains("scope=service%3A%3Auser.auth.xboxlive.com%3A%3AMBI_SSL"));
    }

    #[test]
    fn reads_the_accounts_of_the_older_launcher() {
        let saved = json!({"JEProfile": {"id": "a", "name": "Lua", "skins": [{"state": "INACTIVE", "url": "http://x"}, {"state": "ACTIVE", "url": "http://textures.minecraft.net/texture/1", "variant": "SLIM"}]}});
        assert_eq!(describe("a", &saved), Some(Account { id: "a".into(), name: "Lua".into(), skin: Some("https://textures.minecraft.net/texture/1".into()), slim: true }));
        assert_eq!(describe("a", &json!({})), None);
    }

    #[test]
    fn a_token_says_how_long_it_lasts() {
        // {"xuid":"253","exp":4102444800}
        let token = "e30.eyJ4dWlkIjoiMjUzIiwiZXhwIjo0MTAyNDQ0ODAwfQ.x";
        assert_eq!(claims(token)["xuid"], "253");
        assert!(lasts(&json!({ "access_token": token }), 10) && !lasts(&json!({"access_token": "e30.e30.x"}), 0) && !lasts(&Value::Null, 0));
    }

    #[test]
    fn nicknames_are_the_ones_servers_take() {
        assert!(is_valid_nickname("Lux_1") && !is_valid_nickname("ab") && !is_valid_nickname("com espaço") && !is_valid_nickname("a2345678901234567"));
        assert!(owns(&json!({"items": [{"name": "product_minecraft"}]})) && !owns(&json!({"items": []})));
    }
}
