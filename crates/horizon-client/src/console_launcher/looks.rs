//! The skin a profile plays in: one of the game's, a player's by name, or a file the player copied. It is
//! kept in the profile's folder and stands where neither a server nor an account gives one.
use super::accounts::Account;
use super::profiles::Profile;
use crate::{skins, tab_list};
use horizon_assets::resource_source::ResourceSource;
use horizon_protocol::crypto::offline_uuid;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{fs, io};

/// The chosen one, by its arms.
const FILES: [(&str, bool); 2] = [
    ("horizon-skin-wide.png", false),
    ("horizon-skin-slim.png", true),
];
/// What a file's name ends in when its arms are slim and its pixels may not say so.
const SLIM: &str = ".slim";
/// A skin's file is a few KB.
const MAX_BYTES: u64 = 1 << 20;
const NAMES: [&str; 9] = [
    "steve", "alex", "ari", "efe", "kai", "makena", "noor", "sunny", "zuri",
];

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub name: String,
    pub skin: Arc<[u8]>,
    pub slim: bool,
}

/// Where the player's own files go, and the ones got by name.
pub fn folder(home: &Path) -> PathBuf {
    home.join("skins")
}

fn game(source: Option<&ResourceSource>, path: &str) -> Option<Look> {
    let skin = source?
        .read(&format!("assets/minecraft/textures/{path}.png"))
        .ok()?;
    let name = path.rsplit('/').next()?;
    let (first, rest) = name.split_at(1);
    Some(Look {
        name: first.to_uppercase() + rest,
        skin: skin.into(),
        slim: path.contains("/slim/"),
    })
}

fn file(path: &Path, slim: Option<bool>) -> Option<Look> {
    if path.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    let skin = fs::read(path).ok()?;
    skins::read_skin(&skin).ok()?;
    let name = path.file_stem()?.to_str()?;
    // The column a slim arm leaves clear, which the game fills when it draws the skin.
    let (_, high, rgba) = crate::hud::decode_bytes(&skin).ok()?;
    let clear = high == 64 && rgba[(20 * 64 + 54) * 4 + 3] == 0;
    Some(Look {
        slim: slim.unwrap_or(clear || name.ends_with(SLIM)),
        name: name.trim_end_matches(SLIM).to_owned(),
        skin: skin.into(),
    })
}

/// The profile's: the chosen one, else the one the game gives its player.
pub fn of(
    profile: &Profile,
    account: Option<&Account>,
    source: Option<&ResourceSource>,
) -> Option<Look> {
    let chosen = |(name, slim)| file(&profile.folder.join(name), Some(slim));
    FILES.into_iter().find_map(chosen).or_else(|| {
        let uuid = account.and_then(|account| crate::auth::parse_uuid(&account.uuid));
        let uuid = uuid.unwrap_or_else(|| offline_uuid(&profile.name));
        game(source, tab_list::default_skin(uuid))
    })
}

/// Every one there is to choose, the player's own first.
pub fn all(home: &Path, source: Option<&ResourceSource>) -> Vec<Look> {
    let files = fs::read_dir(folder(home)).into_iter().flatten().flatten();
    let mut all: Vec<Look> = files
        .filter(|entry| entry.path().extension().is_some_and(|e| e == "png"))
        .filter_map(|entry| file(&entry.path(), None))
        .collect();
    all.sort_by_key(|look| look.name.to_lowercase());
    for arms in ["wide", "slim"] {
        let named = |name| game(source, &format!("entity/player/{arms}/{name}"));
        all.extend(NAMES.into_iter().filter_map(named));
    }
    all
}

pub fn choose(profile: &Profile, look: &Look) -> io::Result<()> {
    // Whole before the other goes.
    let part = profile.folder.join(".horizon-skin");
    fs::write(&part, &look.skin)?;
    for (name, slim) in FILES {
        let file = profile.folder.join(name);
        if slim == look.slim {
            fs::rename(&part, file)?;
        } else if file.exists() {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

/// Gets the skin `player` wears, and keeps it among the player's own.
pub fn fetch(home: &Path, player: &str) -> Option<Look> {
    let (name, skin, slim) = skins::fetch_worn(player)?;
    let folder = folder(home);
    let end = if slim { SLIM } else { "" };
    // Not worth refusing the skin for: it is only not there to choose again.
    let _ = fs::create_dir_all(&folder)
        .and_then(|()| fs::write(folder.join(format!("{name}{end}.png")), &skin));
    Some(Look {
        name,
        skin: skin.into(),
        slim,
    })
}

/// The game about to start plays in the profile's.
pub fn start(profile: &Path) {
    let chosen = |(name, slim)| Some((fs::read(profile.join(name)).ok()?, slim));
    if let Some((skin, slim)) = FILES.into_iter().find_map(chosen) {
        skins::wear_offline(&skin, slim);
    }
}
