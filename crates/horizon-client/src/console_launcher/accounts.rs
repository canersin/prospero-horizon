//! The Microsoft accounts signed in on this console. Each is a file in the home's `accounts`, and plays as the
//! profile of its name. A title has no keychain to put the tokens in: whoever can read the title's files can
//! read them, which docs/ps5.md tells the player.
use super::microsoft::{self, Refusal, Services};
use crate::auth::{AuthSession, parse_uuid};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::{fs, thread};

const FOLDER: &str = "accounts";
/// A token with less left than this is renewed before the game starts: it plays on one token.
const RENEW_BEFORE: u64 = 6 * 3600;

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Account {
    pub name: String,
    /// Its Minecraft profile's, 32 digits.
    pub uuid: String,
    pub xuid: Option<String>,
    pub(super) refresh_token: String,
    pub(super) minecraft_token: String,
    pub(super) expires_at: u64,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Account({})", self.name)
    }
}

impl Account {
    fn file(&self, home: &Path) -> PathBuf {
        home.join(FOLDER).join(format!("{}.json", self.uuid))
    }

    pub fn due(&self) -> bool {
        self.expires_at <= microsoft::now().saturating_add(RENEW_BEFORE)
    }

    fn session(&self) -> Option<AuthSession> {
        let mut session =
            AuthSession::new(&self.name, parse_uuid(&self.uuid)?, &self.minecraft_token);
        session.xuid = self.xuid.clone();
        Some(session)
    }
}

pub fn list(home: &Path) -> Vec<Account> {
    let files = fs::read_dir(home.join(FOLDER)).into_iter().flatten();
    let mut all: Vec<Account> = files
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|e| e == "json"))
        .filter_map(|file| serde_json::from_slice(&fs::read(file.path()).ok()?).ok())
        // Its file is named after it.
        .filter(|account: &Account| parse_uuid(&account.uuid).is_some())
        .collect();
    all.sort_by_key(|account| account.name.to_lowercase());
    all
}

pub fn of(home: &Path, profile: &str) -> Option<Account> {
    let mut all = list(home).into_iter();
    all.find(|account| account.name.eq_ignore_ascii_case(profile))
}

/// Only this title's user may read it. Whole or not at all: Microsoft may take the old token back.
pub fn save(home: &Path, account: &Account) -> io::Result<()> {
    let folder = home.join(FOLDER);
    fs::create_dir_all(&folder)?;
    let part = folder.join(".saving");
    let _ = fs::remove_file(&part);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        let _ = fs::set_permissions(&folder, fs::Permissions::from_mode(0o700));
    }
    let mut file = options.open(&part)?;
    file.write_all(&serde_json::to_vec(account)?)?;
    file.sync_all()?;
    fs::rename(&part, account.file(home))
}

pub fn sign_out(home: &Path, account: &Account) -> io::Result<()> {
    fs::remove_file(account.file(home))
}

/// The account with a token good for a while: the one it has, else a new one, which is saved. Its name may
/// have changed since.
pub fn renewed(home: &Path, services: &Services, uuid: &str) -> Result<Account, Refusal> {
    // One at a time: the second finds what the first got.
    static RENEWING: Mutex<()> = Mutex::new(());
    let _one = RENEWING.lock().unwrap_or_else(|e| e.into_inner());
    let find = || list(home).into_iter().find(|account| account.uuid == uuid);
    let account = find().ok_or(Refusal::SignInAgain)?;
    if !account.due() {
        return Ok(account);
    }
    let id = microsoft::client_id(home).ok_or(Refusal::NoClientId)?;
    let new = microsoft::renew(services, &id, &account.refresh_token)?;
    if new.uuid != account.uuid {
        return Err(Refusal::SignInAgain);
    }
    // Signed out meanwhile.
    if find().is_none() {
        return Err(Refusal::SignInAgain);
    }
    if let Err(e) = save(home, &new) {
        eprintln!("Accounts: a renewed one wasn't saved: {e}");
    }
    Ok(new)
}

/// Renews what is due while the player chooses.
pub fn renew_ahead(home: &Path, services: &Services) {
    let due: Vec<Account> = list(home).into_iter().filter(Account::due).collect();
    let (home, services) = (home.to_owned(), services.clone());
    if !due.is_empty() {
        thread::spawn(move || {
            for account in due {
                let _ = renewed(&home, &services, &account.uuid);
            }
        });
    }
}

static OTHERS: OnceLock<Vec<Arc<AuthSession>>> = OnceLock::new();

/// Starts the game as `profile`'s account, if it has one; splitscreen's players can be the others.
pub fn start(home: &Path, profile: &str) {
    let mut others = Vec::new();
    for account in list(home) {
        let Some(session) = account.session() else {
            continue;
        };
        if account.name.eq_ignore_ascii_case(profile) {
            crate::auth::set_current(session);
            crate::auth::prepare_chat_keys(true);
        } else {
            others.push(Arc::new(session));
        }
    }
    let _ = OTHERS.set(others);
}

/// The accounts the launcher left for splitscreen.
pub fn others() -> Vec<Arc<AuthSession>> {
    OTHERS.get().cloned().unwrap_or_default()
}
