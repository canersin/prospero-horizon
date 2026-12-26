//! Signing in with Microsoft on a console (docs/ps5.md, "Accounts"): the device code the player types on a phone,
//! then Xbox Live, XSTS and the Minecraft services, the requests of docs/microsoft-account.md. Tokens and the
//! services' own texts reach neither the screen nor the log.
use super::accounts::Account;
use crate::auth::parse_uuid;
use serde_json::{Value, json};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const SCOPE: &str = "XboxLive.signin offline_access";
const DEVICE_CODE: &str = "urn:ietf:params:oauth:grant-type:device_code";
/// Where a player puts the id of the Azure app this copy signs in as, in the home.
pub const CLIENT_ID: &str = "microsoft-client-id.txt";
/// More than any answer has.
const ANSWER_MAX: u64 = 1 << 20;

/// The app's id: the file's, else the build's. Never Horizon's (docs/forking.md).
pub fn client_id(home: &Path) -> Option<String> {
    let file = std::fs::read_to_string(home.join(CLIENT_ID)).ok();
    let id = file.or_else(|| option_env!("HORIZON_MSA_CLIENT_ID").map(str::to_owned))?;
    let id = id.trim_start_matches('\u{feff}').trim();
    parse_uuid(id).map(|_| id.to_owned())
}

/// Why there is no account, as the key of what the screen says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    NoClientId,
    /// No answer, or a service that is down: what is known about the account stands.
    Unreachable,
    Declined,
    Expired,
    /// Microsoft no longer takes the account's sign-in.
    SignInAgain,
    /// Microsoft doesn't know the app.
    App,
    /// Mojang hasn't approved the app.
    NotApproved,
    NoXbox,
    Country,
    Adult,
    Child,
    NotOwned,
    NoProfile,
    Refused,
}

impl Refusal {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoClientId => "horizon.console.account.no_id",
            Self::Unreachable => "horizon.console.account.unreachable",
            Self::Declined => "horizon.console.account.declined",
            Self::Expired => "horizon.console.account.expired",
            Self::SignInAgain => "horizon.console.account.again",
            Self::App => "horizon.console.account.app",
            Self::NotApproved => "horizon.console.account.not_approved",
            Self::NoXbox => "horizon.console.account.no_xbox",
            Self::Country => "horizon.console.account.country",
            Self::Adult => "horizon.console.account.adult",
            Self::Child => "horizon.console.account.child",
            Self::NotOwned => "horizon.console.account.not_owned",
            Self::NoProfile => "horizon.console.account.no_profile",
            Self::Refused => "horizon.console.account.refused",
        }
    }
}

type Result<T> = std::result::Result<T, Refusal>;

/// Where the requests go: the services, or a test's.
#[derive(Clone)]
pub struct Services {
    pub microsoft: String,
    pub xbox: String,
    pub xsts: String,
    pub minecraft: String,
}

impl Default for Services {
    fn default() -> Self {
        Self {
            microsoft: "https://login.microsoftonline.com/consumers/oauth2/v2.0".into(),
            xbox: "https://user.auth.xboxlive.com/user/authenticate".into(),
            xsts: "https://xsts.auth.xboxlive.com/xsts/authorize".into(),
            minecraft: "https://api.minecraftservices.com".into(),
        }
    }
}

/// What the player types, and where.
#[derive(Clone, PartialEq)]
pub struct Code {
    pub user: String,
    pub address: String,
    device: String,
    every: Duration,
    lasts: Duration,
}

impl std::fmt::Debug for Code {
    // The device's half can be traded for the account.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Code({})", self.user)
    }
}

struct Microsoft {
    access: String,
    refresh: String,
}

pub fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs())
}

fn text(value: &Value, at: &str) -> Option<String> {
    value.pointer(at)?.as_str().map(str::to_owned)
}

enum Body<'a> {
    None,
    Form(&'a [(&'a str, &'a str)]),
    Json(Value),
}

fn send(method: &str, url: &str, token: Option<&str>, body: Body<'_>) -> Result<(u16, Value)> {
    // No redirect: a token goes nowhere but where it was meant to.
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .timeout_connect(Duration::from_secs(10))
        .redirects(0)
        .user_agent(&format!("Horizon/{}", horizon_core::release::VERSION))
        .build();
    let mut request = agent.request(method, url).set("Accept", "application/json");
    if let Some(token) = token {
        request = request.set("Authorization", &format!("Bearer {token}"));
    }
    let answer = match body {
        Body::None => request.call(),
        Body::Form(form) => request.send_form(form),
        Body::Json(json) => {
            let request = request.set("Content-Type", "application/json");
            request.send_string(&json.to_string())
        }
    };
    let host = url.split('/').nth(2).unwrap_or_default();
    let (status, answer) = match answer {
        Ok(answer) => (answer.status(), answer),
        Err(ureq::Error::Status(status, answer)) => (status, answer),
        Err(ureq::Error::Transport(why)) => {
            // The kind alone: its text can have the address asked for, never a token.
            eprintln!("Accounts: {host}: {:?}", why.kind());
            return Err(Refusal::Unreachable);
        }
    };
    if status != 200 {
        eprintln!("Accounts: {host}: {status}");
    }
    if status == 429 || status >= 500 {
        return Err(Refusal::Unreachable);
    }
    let mut read = Vec::new();
    let whole = answer.into_reader().take(ANSWER_MAX).read_to_end(&mut read);
    whole.map_err(|_| Refusal::Unreachable)?;
    // An error can come without a body.
    Ok((status, serde_json::from_slice(&read).unwrap_or(Value::Null)))
}

/// Microsoft's refusals by their codes (RFC 6749 and 8628).
fn refusal(answer: &Value) -> Refusal {
    match answer["error"].as_str() {
        Some("authorization_declined" | "access_denied") => Refusal::Declined,
        Some("expired_token" | "bad_verification_code") => Refusal::Expired,
        Some("invalid_grant") => Refusal::SignInAgain,
        Some("invalid_client" | "unauthorized_client") => Refusal::App,
        _ => Refusal::Refused,
    }
}

/// Asks for a code.
pub fn code(services: &Services, id: &str) -> Result<Code> {
    let url = format!("{}/devicecode", services.microsoft);
    let form = [("client_id", id), ("scope", SCOPE)];
    let (status, answer) = send("POST", &url, None, Body::Form(&form))?;
    let seconds = |at: &str, usual: u64, most: u64| {
        let given = answer[at].as_u64().unwrap_or(usual);
        Duration::from_secs(given.clamp(1, most))
    };
    let (Some(user), Some(device), 200) = (
        text(&answer, "/user_code"),
        text(&answer, "/device_code"),
        status,
    ) else {
        // An id Microsoft doesn't have is an invalid request to it (AADSTS700016).
        return Err(match refusal(&answer) {
            Refusal::Refused if status == 400 => Refusal::App,
            why => why,
        });
    };
    Ok(Code {
        user,
        address: text(&answer, "/verification_uri")
            .unwrap_or_else(|| "https://www.microsoft.com/link".into()),
        device,
        every: seconds("interval", 5, 60),
        lasts: seconds("expires_in", 900, 3600),
    })
}

/// Waits until the player has typed the code. None once `wanted` says nobody waits for it.
fn wait(
    services: &Services,
    id: &str,
    code: &Code,
    wanted: &dyn Fn() -> bool,
) -> Result<Option<Microsoft>> {
    let url = format!("{}/token", services.microsoft);
    let form = [
        ("grant_type", DEVICE_CODE),
        ("client_id", id),
        ("device_code", &code.device),
    ];
    let ends = std::time::Instant::now() + code.lasts;
    let mut every = code.every;
    let mut unreachable = false;
    loop {
        let next = std::time::Instant::now() + every;
        while std::time::Instant::now() < next {
            if !wanted() {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        if std::time::Instant::now() > ends {
            return Err(if unreachable {
                Refusal::Unreachable
            } else {
                Refusal::Expired
            });
        }
        let answer = send("POST", &url, None, Body::Form(&form));
        unreachable = answer.is_err();
        let Ok((status, answer)) = answer else {
            // The player may be typing still.
            every = (every * 2).min(Duration::from_secs(60));
            continue;
        };
        match answer["error"].as_str() {
            Some("authorization_pending") => every = every.min(code.every.max(every / 2)),
            Some("slow_down") => every += Duration::from_secs(5),
            _ => return tokens(status, &answer).map(Some),
        }
    }
}

fn tokens(status: u16, answer: &Value) -> Result<Microsoft> {
    match (
        text(answer, "/access_token"),
        text(answer, "/refresh_token"),
    ) {
        (Some(access), Some(refresh)) if status == 200 => Ok(Microsoft { access, refresh }),
        _ => Err(refusal(answer)),
    }
}

/// The account, once the player has typed the code. None once `wanted` says nobody waits for it.
pub fn sign_in(
    services: &Services,
    id: &str,
    code: &Code,
    wanted: &dyn Fn() -> bool,
) -> Result<Option<Account>> {
    match wait(services, id, code, wanted)? {
        Some(tokens) => account(services, tokens).map(Some),
        None => Ok(None),
    }
}

/// The account as it is now, with a new token.
pub fn renew(services: &Services, id: &str, refresh: &str) -> Result<Account> {
    let url = format!("{}/token", services.microsoft);
    let form = [
        ("grant_type", "refresh_token"),
        ("client_id", id),
        ("refresh_token", refresh),
        ("scope", SCOPE),
    ];
    let (status, answer) = send("POST", &url, None, Body::Form(&form))?;
    account(services, tokens(status, &answer)?)
}

/// From Microsoft's tokens to a player: Xbox Live, XSTS, the Minecraft services, whether the account owns the
/// game, and its profile.
fn account(services: &Services, microsoft: Microsoft) -> Result<Account> {
    let user = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={}", microsoft.access),
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT",
    });
    let (_, xbox) = send("POST", &services.xbox, None, Body::Json(user))?;
    let user = text(&xbox, "/Token").ok_or(Refusal::Refused)?;
    let game = json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [user] },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT",
    });
    let (_, xsts) = send("POST", &services.xsts, None, Body::Json(game))?;
    match xsts["XErr"].as_u64() {
        None => {}
        Some(2148916233) => return Err(Refusal::NoXbox),
        Some(2148916235) => return Err(Refusal::Country),
        Some(2148916236 | 2148916237) => return Err(Refusal::Adult),
        Some(2148916238) => return Err(Refusal::Child),
        Some(_) => return Err(Refusal::Refused),
    }
    let (Some(token), Some(hash)) = (
        text(&xsts, "/Token"),
        text(&xsts, "/DisplayClaims/xui/0/uhs"),
    ) else {
        return Err(Refusal::Refused);
    };
    let (token, lasts) = minecraft(services, &format!("XBL3.0 x={hash};{token}"))?;

    let ask = |path: &str| {
        let url = format!("{}{path}", services.minecraft);
        send("GET", &url, Some(&token), Body::None)
    };
    let (status, owned) = ask("/entitlements/mcstore")?;
    let items = owned["items"].as_array().filter(|_| status == 200);
    let game = |item: &Value| {
        matches!(
            item["name"].as_str(),
            Some("game_minecraft" | "product_minecraft")
        )
    };
    if !items.ok_or(Refusal::Refused)?.iter().any(game) {
        return Err(Refusal::NotOwned);
    }
    let (status, profile) = ask("/minecraft/profile")?;
    if status == 404 {
        return Err(Refusal::NoProfile);
    }
    let uuid = text(&profile, "/id").and_then(|id| parse_uuid(&id));
    let (Some(uuid), Some(name)) = (uuid, text(&profile, "/name")) else {
        return Err(Refusal::Refused);
    };
    Ok(Account {
        name,
        uuid: format!("{uuid:032x}"),
        xuid: text(&xsts, "/DisplayClaims/xui/0/xid"),
        refresh_token: microsoft.refresh,
        minecraft_token: token,
        expires_at: now().saturating_add(lasts.min(7 * 86_400)),
    })
}

/// The Minecraft token and how long it lasts. `launcher/login` first, as Horizon's launcher asks: the other's
/// token names no profile for a new account.
fn minecraft(services: &Services, xbox: &str) -> Result<(String, u64)> {
    let taken = |answer: &Value| {
        let lasts = answer["expires_in"].as_u64().unwrap_or(86_400);
        text(answer, "/access_token").map(|token| (token, lasts))
    };
    let url = format!("{}/launcher/login", services.minecraft);
    let body = json!({ "xtoken": xbox, "platform": "PC_LAUNCHER" });
    if let Ok((200, answer)) = send("POST", &url, None, Body::Json(body))
        && let Some(token) = taken(&answer)
    {
        return Ok(token);
    }
    let url = format!("{}/authentication/login_with_xbox", services.minecraft);
    let body = json!({ "identityToken": xbox });
    match send("POST", &url, None, Body::Json(body))? {
        (200, answer) => taken(&answer).ok_or(Refusal::Refused),
        (403, _) => Err(Refusal::NotApproved),
        _ => Err(Refusal::Refused),
    }
}
