//! Horizon's mod registry from inside the game (Options > Mods > Browse mods,
//! docs/design/mod-hotload.md): the same `index.json` the launcher reads (the
//! one its verified registry list pins, `index::record`), the
//! projects this game can install, and installing one exactly as the launcher
//! does (`launcher/src/browser/horizon.rs`, `install_version`): downloaded into
//! `mod-browser/downloads/`, checked against the index (size, SHA-256, the
//! author's signature, the file's own manifest), moved into `horizon-mods/`
//! and recorded in `mod-browser.json`, so the launcher lists, updates and
//! removes it as one of its own.
//!
//! The launcher is a separate workspace, so this is the small part of it the
//! game needs. Everything here blocks: the game runs it on a worker
//! (`game/interface/mod_browser.rs`).
use crate::mod_browser::Listing;
use horizon_mod_package::index::{self, Index, Kind, Project, Trust, Version};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The Minecraft version this game is: the registry's `game`.
pub const GAME: &str = horizon_core::version::VERSION_ID;
/// The registry's pages on the website, `<SITE>/<id>`.
pub const SITE: &str = "https://playhorizon.dev/mods";
/// What the launcher's browser installed (`installed::MANIFEST`).
pub const MANIFEST: &str = "mod-browser.json";
/// Where a download waits for its checks.
const DOWNLOADS: &str = "mod-browser/downloads";
/// The game asks the registry by this name.
const AGENT: &str = concat!(
    "horizon-rust/horizon/",
    env!("CARGO_PKG_VERSION"),
    " (in-game mod browser)"
);

/// `HORIZON_MOD_INDEX` (a file or an `https://` address, for a test registry),
/// as the launcher reads it; None for Horizon's registry.
pub fn location() -> Option<String> {
    std::env::var("HORIZON_MOD_INDEX")
        .ok()
        .filter(|v| !v.is_empty())
}

/// A local test registry: its files may be `file://` paths.
fn is_local(at: &str) -> bool {
    !at.starts_with("https://")
}

/// The test registry at `at`, else the index the launcher last verified for
/// `home`: the game never fetches Horizon's registry itself.
pub fn load_index(home: &Path, at: Option<&str>) -> Result<Index, String> {
    match at {
        Some(at) if is_local(at) => Index::parse_local(&fetch_text(at)?),
        Some(at) => Index::parse(&fetch_text(at)?),
        None => Index::parse(&index::record::read(home, None)?),
    }
}

fn fetch_text(at: &str) -> Result<String, String> {
    if !at.starts_with("https://") {
        return fs::read_to_string(at).map_err(|e| format!("{at}: {e}"));
    }
    let response = ureq::get(at)
        .set("User-Agent", AGENT)
        .call()
        .map_err(|e| match e {
            ureq::Error::Status(code, _) => format!("the mod registry answered {code}"),
            ureq::Error::Transport(t) => format!("the mod registry can't be reached: {t}"),
        })?;
    let mut text = String::new();
    response
        .into_reader()
        .take(index::record::MAX_INDEX)
        .read_to_string(&mut text)
        .map_err(|e| e.to_string())?;
    Ok(text)
}

/// Whether [`install`] takes WebAssembly mods too: a PlayStation 5 has no other launcher that would.
pub const TAKES_WASM: bool = cfg!(target_vendor = "ps5");

/// Whether a package has code [`install`] doesn't take.
fn has_code(manifest: &horizon_mod_package::Manifest) -> bool {
    manifest.native.is_some() || (manifest.wasm.is_some() && !TAKES_WASM)
}

/// The version of mod `p` this game installs: the newest for this Minecraft version that wasn't taken
/// down and has no code it doesn't take.
pub fn installable<'a>(index: &Index, p: &'a Project) -> Option<&'a Version> {
    if p.kind != Kind::Mod {
        return None;
    }
    // A WebAssembly mod may declare no more than a content mod does.
    index.installable(p, GAME).filter(|v| {
        let runs = v.wasm.is_none() || (TAKES_WASM && v.wasm_incompatible().is_none());
        runs && v.capabilities.known() == [horizon_mod_package::Capability::Registries]
    })
}

/// The registry's projects the browser offers, most downloaded first: content
/// mods this game installs, with the version installed in `home` when there is
/// one.
pub fn listings(index: &Index, home: &Path) -> Vec<Listing> {
    let installed = Installed::load(home).unwrap_or_default();
    let mut out: Vec<Listing> = index
        .projects
        .iter()
        .filter_map(|p| {
            let v = installable(index, p)?;
            Some(Listing {
                id: p.id.clone(),
                name: p.name.clone(),
                summary: p.summary.clone(),
                description: p.description.clone(),
                authors: p.authors.clone(),
                license: p.license.clone(),
                categories: p.categories.clone(),
                tags: p.tags.clone(),
                version: v.version.clone(),
                published: v.published.clone(),
                changelog: v.changelog.clone(),
                downloads: p.downloads,
                page: format!("{SITE}/{}", p.id),
                installed: installed.version_of(home, &p.id),
            })
        })
        .collect();
    out.sort_by(|a, b| b.downloads.cmp(&a.downloads).then(a.name.cmp(&b.name)));
    out
}

/// Why [`install`] refuses a mod with code, which the index doesn't always know of.
pub const HAS_CODE: &str = "code mods are installed and updated in the launcher";

/// What [`install`] did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Done {
    pub id: String,
    pub version: String,
    /// Checked against the author's key, or unsigned (the SHA-256 still pins
    /// the reviewed file).
    pub verified: bool,
}

/// [`install`] by the index the launcher verified for `home` as it is now,
/// read again under the folder's install lock: the launcher may have moved on,
/// or cleared it, since the page was read. A test registry's `index` is used
/// as given. Also returns the index it went by: None when there is none now.
pub fn install_current(
    index: Arc<Index>,
    home: &Path,
    id: &str,
    get: &dyn Fn(&str, u64) -> Result<Vec<u8>, String>,
) -> (Result<Done, String>, Option<Arc<Index>>) {
    let _lock = match horizon_mod_package::install_lock::lock_home(home) {
        Ok(lock) => lock,
        Err(e) => {
            let e = format!("cannot lock mod browser in {}: {e}", home.display());
            return (Err(e), Some(index));
        }
    };
    let index = match location() {
        Some(_) => index,
        None => match load_index(home, None) {
            Ok(index) => Arc::new(index),
            Err(e) => return (Err(e), None),
        },
    };
    (install(&index, home, id, get), Some(index))
}

/// Installs the newest installable version of the registry's content mod `id`
/// into the game folder `home`, as the launcher does: `horizon-mods/<id>.hmod`,
/// recorded in `mod-browser.json`. Turning it on is the caller's
/// (`horizon-mods.txt` belongs to the game's settings). `get` downloads a file
/// of at most `max` bytes (the network, or a test's files).
pub fn install(
    index: &Index,
    home: &Path,
    id: &str,
    get: &dyn Fn(&str, u64) -> Result<Vec<u8>, String>,
) -> Result<Done, String> {
    let p = index
        .project(id)
        .ok_or_else(|| format!("{id} isn't in Horizon's registry"))?;
    let v = installable(index, p)
        .ok_or_else(|| format!("{} has no version this game can install", p.name))?;
    let relative = format!("{}/{id}.hmod", crate::mod_list::DIR);
    let target = home.join(&relative);
    // Share the entire read/modify/write transaction with the launcher's installers.
    let _lock = horizon_mod_package::install_lock::lock_home(home)
        .map_err(|e| format!("cannot lock mod browser in {}: {e}", home.display()))?;
    let mut list = Installed::load(home)?;
    let ours = list.position(id);
    let old_file = ours.and_then(|i| list.entries[i]["file"].as_str().map(str::to_owned));
    // A missing file does not relinquish the launcher's native pin or change its kind.
    if (ours.is_some() && old_file.as_deref() != Some(relative.as_str()))
        || home
            .join(crate::mod_list::NATIVE_DIR)
            .join(format!("{id}.hmod"))
            .exists()
    {
        return Err(HAS_CODE.into());
    }
    if target.exists() && old_file.as_deref() == Some(relative.as_str()) {
        let package = horizon_mod_package::Package::read(&target)?;
        if has_code(&package.manifest) {
            return Err(HAS_CODE.into());
        }
    }
    if let Some(i) = ours
        && list.entries[i]["version"].as_str() == Some(v.version.as_str())
        && target.exists()
    {
        return Ok(Done {
            id: id.to_owned(),
            version: v.version.clone(),
            verified: list.entries[i]["verdict"].as_str() == Some("Verified"),
        });
    }
    // Never over a mod the player put there themselves.
    let theirs = target.exists() && old_file.as_deref() != Some(relative.as_str());
    if theirs || home.join(crate::mod_list::DIR).join(id).is_dir() {
        return Err(format!(
            "a mod with the id {id} is already in {}: move it away first",
            crate::mod_list::DIR
        ));
    }
    if let Some(other) = list.taken_by(&relative, id) {
        return Err(format!("{relative} belongs to {other}: remove it first"));
    }
    let bytes = get(&v.file.url, v.file.size)?;
    let staging = home.join(DOWNLOADS);
    fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    let download = staging.join(format!("{id}.hmod.part"));
    fs::write(&download, &bytes).map_err(|e| format!("{}: {e}", download.display()))?;
    let checked = || -> Result<_, String> {
        let trust = index::check_file(index, p, v, &download)?;
        let package = horizon_mod_package::Package::read(&download)?;
        if has_code(&package.manifest) {
            return Err(HAS_CODE.into());
        }
        Ok(trust)
    };
    let trust = checked().inspect_err(|_| {
        let _ = fs::remove_file(&download);
    })?;
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::rename(&download, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    let verified = trust == Trust::Verified;
    list.record(entry(p, v, "mod", &relative, trust));
    list.save(home)?;
    Ok(Done {
        id: id.to_owned(),
        version: v.version.clone(),
        verified,
    })
}

/// The newest version of shader pack `p` this game can load.
pub fn installable_shader<'a>(index: &Index, p: &'a Project) -> Option<&'a Version> {
    let shader = matches!(p.kind, Kind::Shader | Kind::ShaderPack);
    index.installable(p, GAME).filter(|_| shader)
}

/// The content mods `p` needs, first the ones the others need, and `p` itself: what [`install`] has to
/// put in for it to run. None when one of them has code.
pub fn with_needed<'a>(index: &'a Index, p: &'a Project) -> Option<Vec<&'a Project>> {
    fn add<'a>(
        index: &'a Index,
        p: &'a Project,
        path: &mut Vec<&'a str>,
        all: &mut Vec<&'a Project>,
    ) -> bool {
        if all.iter().any(|known| known.id == p.id) || path.contains(&p.id.as_str()) {
            return true;
        }
        let Some(version) = installable(index, p) else {
            return false;
        };
        path.push(&p.id);
        let found = version.requirements().iter().all(|needed| {
            index
                .project(&needed.id)
                .is_some_and(|needed| add(index, needed, path, all))
        });
        path.pop();
        all.push(p);
        found
    }
    let mut all = Vec::new();
    add(index, p, &mut Vec::new(), &mut all).then_some(all)
}

/// Installs shader pack `id` into `shaderpacks/` of the game folder `home`, checked and recorded as
/// [`install`] does; its file name there.
pub fn install_shader(
    index: &Index,
    home: &Path,
    id: &str,
    get: &dyn Fn(&str, u64) -> Result<Vec<u8>, String>,
) -> Result<String, String> {
    let p = index
        .project(id)
        .ok_or_else(|| format!("{id} isn't in Horizon's registry"))?;
    let v = installable_shader(index, p)
        .ok_or_else(|| format!("{} has no version this game can install", p.name))?;
    let name = v.file.name.as_str();
    let plain = !name.starts_with('.') && !name.contains(['/', '\\', ':']);
    if name.is_empty() || !plain {
        return Err(format!("{name} is not a file name"));
    }
    let _lock = horizon_mod_package::install_lock::lock_home(home)
        .map_err(|e| format!("cannot lock mod browser in {}: {e}", home.display()))?;
    let mut list = Installed::load(home)?;
    let relative = format!("{}/{name}", crate::shader_pack_list::DIR);
    let target = home.join(&relative);
    let ours = list.position(id).map(|i| list.entries[i].clone());
    let old_file = ours.as_ref().and_then(|e| e["file"].as_str());
    let same = ours
        .as_ref()
        .is_some_and(|e| e["version"].as_str() == Some(&v.version));
    if same && old_file == Some(&relative) && target.exists() {
        return Ok(name.to_owned());
    }
    if let Some(other) = list.taken_by(&relative, id) {
        return Err(format!("{relative} belongs to {other}: remove it first"));
    }
    // Never over a pack the player put there themselves.
    if target.exists() && old_file != Some(&relative) {
        return Err(format!("{relative} is already there: move it away first"));
    }
    let bytes = get(&v.file.url, v.file.size)?;
    let staging = home.join(DOWNLOADS);
    fs::create_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    // Its ending says what it is to the checks.
    let download = staging.join(name);
    fs::write(&download, &bytes).map_err(|e| format!("{}: {e}", download.display()))?;
    let trust = index::check_file(index, p, v, &download).inspect_err(|_| {
        let _ = fs::remove_file(&download);
    })?;
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    fs::rename(&download, &target).map_err(|e| format!("{}: {e}", target.display()))?;
    let replaced = old_file
        .filter(|old| *old != relative)
        .map(|old| home.join(old));
    list.record(entry(p, v, "shader", &relative, trust));
    list.save(home)?;
    if let Some(replaced) = replaced {
        let _ = fs::remove_file(replaced);
    }
    Ok(name.to_owned())
}

/// `mod-browser.json`'s entry for an installed project.
fn entry(p: &Project, v: &Version, kind: &str, file: &str, trust: Trust) -> serde_json::Value {
    serde_json::json!({
        "source": "horizon",
        "project": p.id,
        "slug": p.id,
        "title": p.name,
        "kind": kind,
        "version": v.version,
        "number": v.version,
        "file": file,
        "checksum": format!("SHA-256:{}", v.file.sha256),
        "page": format!("{SITE}/{}", p.id),
        "dependency": false,
        "verdict": if trust == Trust::Verified { "Verified" } else { "Unsigned" },
    })
}

/// The file `id` of `source` (`horizon`, `modrinth`) was installed to in the game folder `home`, when it is
/// still there.
pub fn installed_file(home: &Path, source: &str, id: &str) -> Option<String> {
    let list = Installed::load(home).ok()?;
    let ours = |e: &&serde_json::Value| e["source"] == source && e["project"] == id;
    let file = list.entries.iter().find(ours)?["file"].as_str()?;
    home.join(file).exists().then(|| file.to_owned())
}

/// Records Modrinth's resource pack `id`, now `file` in the game folder `home`.
pub fn record_pack(home: &Path, id: &str, title: &str, file: &str) -> Result<(), String> {
    let _lock = horizon_mod_package::install_lock::lock_home(home)
        .map_err(|e| format!("cannot lock mod browser in {}: {e}", home.display()))?;
    let mut list = Installed::load(home)?;
    let other = |e: &serde_json::Value| !(e["source"] == "modrinth" && e["project"] == id);
    list.entries.retain(other);
    list.entries.push(serde_json::json!({
        "source": "modrinth",
        "project": id,
        "slug": id,
        "title": title,
        "kind": "resource-pack",
        "version": "",
        "number": "",
        "file": file,
        "checksum": "",
        "page": format!("https://modrinth.com/resourcepack/{id}"),
        "dependency": false,
        "verdict": "",
    }));
    list.save(home)
}

/// Downloads `url` (at most `max` bytes): `https://` only, or a `file://` path
/// when the index itself is a local test registry.
pub fn download(url: &str, max: u64) -> Result<Vec<u8>, String> {
    if let Some(path) = url.strip_prefix("file://") {
        if !location().is_some_and(|at| is_local(&at)) {
            return Err(format!("{url} is not an https address"));
        }
        return fs::read(path).map_err(|e| format!("{path}: {e}"));
    }
    if !url.starts_with("https://") {
        return Err(format!("{url} is not an https address"));
    }
    let response = ureq::get(url)
        .set("User-Agent", AGENT)
        .call()
        .map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    response
        .into_reader()
        .take(max + 1)
        .read_to_end(&mut body)
        .map_err(|e| e.to_string())?;
    if body.len() as u64 > max {
        return Err(format!("{url} is larger than the index says"));
    }
    Ok(body)
}

/// `mod-browser.json`, kept as JSON values so the launcher's entries this
/// game doesn't model (Modrinth resource packs, ported Java mods) are written
/// back as they were.
#[derive(Debug, Default)]
struct Installed {
    entries: Vec<serde_json::Value>,
}

impl Installed {
    fn load(home: &Path) -> Result<Self, String> {
        let path = home.join(MANIFEST);
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(error) => return Err(format!("{}: {error}", path.display())),
        };
        let value: serde_json::Value =
            serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        let entries = value["entries"]
            .as_array()
            .ok_or_else(|| format!("{}: entries must be an array", path.display()))?
            .clone();
        Ok(Self { entries })
    }

    fn save(&self, home: &Path) -> Result<(), String> {
        let path = home.join(MANIFEST);
        let part = home.join(format!(".{MANIFEST}.part"));
        let text = serde_json::to_string_pretty(&serde_json::json!({ "entries": self.entries }))
            .map_err(|e| e.to_string())?;
        fs::write(&part, text).map_err(|e| format!("{}: {e}", part.display()))?;
        fs::rename(&part, &path).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The registry's entry for project `id`.
    fn position(&self, id: &str) -> Option<usize> {
        self.entries
            .iter()
            .position(|e| e["source"] == "horizon" && e["project"] == id)
    }

    /// The title of another entry that owns `file`.
    fn taken_by(&self, file: &str, id: &str) -> Option<String> {
        self.entries
            .iter()
            .find(|e| e["file"] == file && !(e["source"] == "horizon" && e["project"] == id))
            .map(|e| e["title"].as_str().unwrap_or("another mod").to_owned())
    }

    fn record(&mut self, entry: serde_json::Value) {
        let id = entry["project"].clone();
        self.entries
            .retain(|e| !(e["source"] == "horizon" && e["project"] == id));
        self.entries.push(entry);
    }

    /// The version of `id` installed from the registry whose file is still
    /// there; for a `horizon-mods/<id>.hmod` put there another way, its
    /// manifest's version.
    fn version_of(&self, home: &Path, id: &str) -> Option<String> {
        if let Some(e) = self.position(id).map(|i| &self.entries[i])
            && let (Some(version), Some(file)) = (e["version"].as_str(), e["file"].as_str())
            && home.join(file).exists()
        {
            return Some(version.to_owned());
        }
        let path: PathBuf = home.join(crate::mod_list::DIR).join(format!("{id}.hmod"));
        horizon_mod_package::Package::read(&path)
            .ok()
            .filter(|p| p.manifest.id == id)
            .map(|p| p.manifest.version)
    }
}

#[cfg(test)]
mod tests;
