//! What a profile can have besides its worlds, and where more of it comes from: resource packs from Modrinth,
//! shader packs and mods from Horizon's registry. Only what can run on a console is offered: no mod
//! with native code, which the desktop launcher builds a game with.
use super::gallery::Art;
use super::profiles::{self, Pack, Profile};
use crate::mod_list::{self, ModList};
use crate::{mod_registry, pack_browser, shader_pack_list};
use horizon_mod_package::index::{Index, Project};
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Packs,
    Shaders,
    Mods,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Packs, Kind::Shaders, Kind::Mods];

    pub fn title(self) -> &'static str {
        match self {
            Kind::Packs => "horizon.console.packs",
            Kind::Shaders => "horizon.console.shaders",
            Kind::Mods => "horizon.console.mods",
        }
    }
}

/// Something the profile has.
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub on: bool,
    pub art: Art,
    pack: Option<Pack>,
}

/// Something it can get.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub downloads: u64,
    pub installed: bool,
    pub art: Option<Art>,
}

const SHADER: &str = "pickedShaderPack:";

pub fn items(home: &Path, profile: &Profile, kind: Kind) -> io::Result<Vec<Item>> {
    let folder = &profile.folder;
    Ok(match kind {
        Kind::Packs => (profiles::packs(home, profile)?.into_iter())
            .map(|pack| Item {
                id: pack.id.clone(),
                name: pack.name.clone(),
                on: pack.on,
                art: Art::Pack(pack.path.clone()),
                pack: Some(pack),
            })
            .collect(),
        Kind::Shaders => {
            let packs = folder.join(shader_pack_list::DIR);
            let (picked, _) = shader_pack_list::resolve(&packs, &shader(folder)?);
            (shader_pack_list::scan(&packs).into_iter())
                .map(|pack| Item {
                    on: pack.key == picked,
                    id: pack.key,
                    art: Art::Pack(packs.join(&pack.file)),
                    name: pack.title.trim_end_matches(".zip").to_owned(),
                    pack: None,
                })
                .collect()
        }
        Kind::Mods => {
            let on = ModList::load(folder).enabled;
            let files = match fs::read_dir(folder.join(mod_list::DIR)) {
                Ok(files) => files.flatten().map(|file| file.path()).collect(),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
                Err(e) => return Err(e),
            };
            let mut all: Vec<Item> = (files.iter())
                .filter_map(|file| Some((file, horizon_mod_package::Package::read(file).ok()?)))
                .map(|(file, package)| Item {
                    art: Art::Mod(file.clone()),
                    on: on.contains(&package.manifest.id),
                    id: package.manifest.id,
                    name: package.manifest.name,
                    pack: None,
                })
                .collect();
            all.sort_by_key(|item| item.name.to_lowercase());
            all
        }
    })
}

/// Turns it on or off. One shader pack is on at a time.
pub fn switch(profile: &Profile, kind: Kind, item: &Item) -> io::Result<()> {
    let folder = &profile.folder;
    match (kind, &item.pack) {
        (Kind::Packs, Some(pack)) => profiles::switch_pack(profile, pack),
        (Kind::Packs, None) => Ok(()),
        (Kind::Shaders, _) => pick_shader(folder, if item.on { "" } else { &item.id }),
        (Kind::Mods, _) => {
            let mut mods = ModList::load(folder);
            if item.on {
                mods.enabled.remove(&item.id);
            } else {
                mods.enabled.insert(item.id.clone());
            }
            mods.save(folder);
            Ok(())
        }
    }
}

fn graphics(folder: &Path) -> io::Result<String> {
    match fs::read_to_string(folder.join(crate::graphics::FILE)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        text => text,
    }
}

fn shader(folder: &Path) -> io::Result<String> {
    let text = graphics(folder)?;
    let picked = text.lines().find_map(|line| line.strip_prefix(SHADER));
    Ok(picked.unwrap_or_default().trim().to_owned())
}

/// Only its own line: what the game hasn't chosen for this console yet stays unchosen.
fn pick_shader(folder: &Path, key: &str) -> io::Result<()> {
    let text = graphics(folder)?;
    let mut lines: Vec<&str> = (text.lines())
        .filter(|line| !line.starts_with(SHADER))
        .collect();
    let picked = format!("{SHADER}{key}");
    lines.push(&picked);
    fs::write(folder.join(crate::graphics::FILE), lines.join("\n") + "\n")
}

/// A transfer the player waits for: `moved` hears how many bytes have come, and says whether to go on.
type Moved<'a> = dyn Fn(u64) -> bool + 'a;

pub(super) fn fetch(url: &str, max: u64, moved: &Moved<'_>) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err(format!("{url} is not an https address"));
    }
    let agent = ureq::AgentBuilder::new()
        .https_only(true)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .user_agent(concat!("prospero-horizon/", env!("CARGO_PKG_VERSION")))
        .build();
    let answer = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut reader = answer.into_reader();
    let mut body = Vec::new();
    let mut piece = vec![0; 1 << 16];
    loop {
        let read = reader.read(&mut piece).map_err(|e| e.to_string())?;
        if read == 0 {
            return Ok(body);
        }
        body.extend_from_slice(&piece[..read]);
        if body.len() as u64 > max {
            return Err(format!("{url} is larger than it should be"));
        }
        if !moved(body.len() as u64) {
            return Err("stopped".into());
        }
    }
}

/// Horizon's registry as its signed list has it now, or had it when it was last asked.
fn registry(home: &Path, folder: &Path) -> Result<Index, String> {
    // A test's, or a player's own.
    let own = mod_registry::location();
    if own.is_none() {
        match horizon_hooks::engine::refresh_registry(&home.join("registry"), folder) {
            Some(Err(why)) => eprintln!("Registry: {why}"),
            Some(Ok(())) => {}
            None => return Err("this build has no registry".into()),
        }
    }
    mod_registry::load_index(folder, own.as_deref())
}

fn offered(index: &Index, project: &Project, kind: Kind) -> bool {
    match kind {
        Kind::Mods => mod_registry::with_needed(index, project).is_some(),
        _ => mod_registry::installable_shader(index, project).is_some(),
    }
}

/// What there is for `query`, the most downloaded first.
pub fn offers(
    home: &Path,
    folder: &Path,
    kind: Kind,
    query: &str,
    moved: &Moved<'_>,
) -> Result<Vec<Offer>, String> {
    if kind == Kind::Packs {
        let get = |url: &str, max: usize| fetch(url, max as u64, moved);
        let hits = pack_browser::find(query, &get)?.into_iter();
        return Ok(hits
            .map(|hit| Offer {
                installed: mod_registry::installed_file(folder, "modrinth", &hit.id).is_some(),
                id: hit.id,
                name: hit.title,
                summary: hit.description,
                downloads: hit.downloads,
                art: (!hit.icon_url.is_empty()).then_some(Art::Web(hit.icon_url)),
            })
            .collect());
    }
    let index = registry(home, folder)?;
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let mut found: Vec<Offer> = (index.projects.iter())
        .filter(|p| {
            let text = format!("{} {} {}", p.name, p.summary, p.tags.join(" ")).to_lowercase();
            words.iter().all(|word| text.contains(word)) && offered(&index, p, kind)
        })
        .map(|p| Offer {
            id: p.id.clone(),
            name: p.name.clone(),
            summary: p.summary.clone(),
            downloads: p.downloads,
            art: p.icon.clone().map(Art::Web),
            installed: mod_registry::installed_file(folder, "horizon", &p.id).is_some(),
        })
        .collect();
    found.sort_by(|a, b| {
        b.downloads
            .cmp(&a.downloads)
            .then_with(|| a.name.cmp(&b.name))
    });
    Ok(found)
}

/// Gets it and turns it on, with what it needs. The [`Item::id`] it is now.
pub fn get(
    home: &Path,
    profile: &Profile,
    kind: Kind,
    offer: &Offer,
    moved: &Moved<'_>,
) -> Result<String, String> {
    let folder = &profile.folder;
    let before = mod_registry::installed_file;
    let id = match kind {
        Kind::Packs => {
            let file = match before(folder, "modrinth", &offer.id) {
                Some(file) => file.trim_start_matches("resourcepacks/").to_owned(),
                None => {
                    let packs = folder.join("resourcepacks");
                    let get = |url: &str, max: usize| fetch(url, max as u64, moved);
                    let game = mod_registry::GAME;
                    let file = pack_browser::install(&offer.id, game, &packs, &get)?;
                    let at = format!("resourcepacks/{file}");
                    mod_registry::record_pack(folder, &offer.id, &offer.name, &at)?;
                    file
                }
            };
            format!("file/{file}")
        }
        Kind::Shaders => {
            let index = registry_kept(folder)?;
            let get = |url: &str, max: u64| fetch(url, max, moved);
            let file = mod_registry::install_shader(&index, folder, &offer.id, &get)?;
            let packs = shader_pack_list::scan(&folder.join(shader_pack_list::DIR));
            let pack = packs.into_iter().find(|pack| pack.file == file);
            pack.ok_or("the game can't read it")?.key
        }
        Kind::Mods => {
            let index = registry_kept(folder)?;
            let project = index.project(&offer.id).ok_or("it was taken down")?;
            let needed = mod_registry::with_needed(&index, project)
                .ok_or("it needs a mod that can't run here")?;
            let get = |url: &str, max: u64| fetch(url, max, moved);
            for project in &needed {
                mod_registry::install(&index, folder, &project.id, &get).map_err(|why| {
                    if why == mod_registry::HAS_CODE {
                        crate::lang::tr("horizon.console.mods.code", &[&project.name])
                    } else {
                        why
                    }
                })?;
            }
            let mut mods = ModList::load(folder);
            mods.enabled.extend(needed.iter().map(|p| p.id.clone()));
            mods.save(folder);
            offer.id.clone()
        }
    };
    let items = items(home, profile, kind).map_err(|e| e.to_string())?;
    let item = items.iter().find(|item| item.id == id);
    let item = item.ok_or("the game can't read it")?;
    if !item.on {
        switch(profile, kind, item).map_err(|e| e.to_string())?;
    }
    Ok(id)
}

/// The registry [`offers`] read last.
fn registry_kept(folder: &Path) -> Result<Index, String> {
    mod_registry::load_index(folder, mod_registry::location().as_deref())
}

#[cfg(test)]
mod tests;
