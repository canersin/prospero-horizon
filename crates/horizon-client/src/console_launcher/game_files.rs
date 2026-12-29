//! The game's files on a console that has none (docs/ps5.md, "Game files"): the player's own download from
//! Mojang, each file checked against the hash Mojang lists, then put together with the title's computed tables
//! (docs/prepare-without-java.md). A console makes some ten files a second, so what would be thousands of small
//! ones is a few large ones on the way, and two in the end, which tools/ps5/title/pack.c shows as the files they
//! hold. A download that stopped keeps what it got.
use horizon_core::prepared_files;
use horizon_prepare::facts::{self, Sources};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

/// How many files come at a time: most are small.
const WORKERS: usize = 12;
const TRIES: usize = 3;
/// What is read of a file at a time.
const PIECE: usize = 1 << 16;

/// Where the prepared files belong, on a console without them, and where the title's tables are.
#[derive(Clone, Debug)]
pub struct Missing {
    resources: PathBuf,
    tables: PathBuf,
}

impl Missing {
    /// None when the files are there.
    pub fn at(resources: &Path, tables: &Path) -> Option<Self> {
        // The preparation's last file.
        let there = resources.join("horizon-resources.json").is_file();
        (!there).then(|| Self {
            resources: resources.to_owned(),
            tables: tables.to_owned(),
        })
    }

    pub fn resources(&self) -> &Path {
        &self.resources
    }

    /// Beside the prepared files, so that a finished file moves there at once.
    fn beside(&self, what: &str) -> PathBuf {
        let mut name = self.resources.clone().into_os_string();
        name.push(what);
        name.into()
    }
}

/// A file as its publisher lists it.
struct File {
    url: String,
    /// None for one of the many that go to the [`Store`].
    path: Option<PathBuf>,
    sha1: String,
    size: Option<u64>,
}

const HASH: usize = 40;

/// The objects that came, one after the other in one file: each one's hash, length and bytes.
struct Store {
    file: fs::File,
    /// Where the next one goes.
    end: u64,
    has: HashMap<String, (u64, u64)>,
}

impl Store {
    /// With the objects that are whole, up to the first that isn't: writing stopped there.
    fn open(path: &Path) -> std::io::Result<Self> {
        let mut file = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(path)?;
        let size = file.metadata()?.len();
        let mut store = (0, HashMap::new());
        let mut head = [0; HASH + 8];
        while file.read_exact(&mut head).is_ok() {
            let length = u64::from_le_bytes(std::array::from_fn(|i| head[HASH + i]));
            let start = store.0 + head.len() as u64;
            if start.checked_add(length).is_none_or(|end| end > size) {
                break;
            }
            let mut bytes = vec![0; length as usize];
            file.read_exact(&mut bytes)?;
            let sha1 = hash(&bytes);
            if sha1.as_bytes() != &head[..HASH] {
                break;
            }
            store.0 = start + length;
            store.1.insert(sha1, (start, length));
        }
        Ok(Self {
            file,
            end: store.0,
            has: store.1,
        })
    }

    fn add(&mut self, sha1: &str, bytes: &[u8]) -> std::io::Result<()> {
        let mut whole = Vec::with_capacity(HASH + 8 + bytes.len());
        whole.extend_from_slice(sha1.as_bytes());
        whole.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        whole.extend_from_slice(bytes);
        self.file.seek(SeekFrom::Start(self.end))?;
        self.file.write_all(&whole)?;
        let start = self.end + (HASH + 8) as u64;
        self.end += whole.len() as u64;
        self.has
            .insert(sha1.to_owned(), (start, bytes.len() as u64));
        Ok(())
    }

    fn read(&mut self, sha1: &str) -> std::io::Result<Vec<u8>> {
        let (start, length) = *self.has.get(sha1).ok_or(std::io::ErrorKind::NotFound)?;
        let mut bytes = vec![0; length as usize];
        self.file.seek(SeekFrom::Start(start))?;
        self.file.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

fn held(store: &Mutex<Store>) -> std::sync::MutexGuard<'_, Store> {
    store.lock().unwrap_or_else(|e| e.into_inner())
}

/// Where Mojang has the version this Horizon plays.
#[derive(Clone)]
pub struct Mojang {
    pub version: String,
    pub version_sha1: String,
    pub client_sha1: String,
    pub objects: String,
}

impl Mojang {
    pub fn pinned() -> Result<Self, String> {
        let lock = include_str!("../../../../research-lock.json");
        let lock: Value = serde_json::from_str(lock).map_err(|e| e.to_string())?;
        let game = &lock["minecraft"];
        let (id, sha1) = (text(game, "version")?, text(game, "manifest_sha1")?);
        Ok(Self {
            version: format!("https://piston-meta.mojang.com/v1/packages/{sha1}/{id}.json"),
            version_sha1: sha1,
            client_sha1: text(game, "client_sha1")?,
            objects: "https://resources.download.minecraft.net".into(),
        })
    }
}

fn text(value: &Value, key: &str) -> Result<String, String> {
    let found = value[key].as_str().map(str::to_owned);
    found.ok_or_else(|| format!("no {key}"))
}

/// What a download shares between its threads.
struct Download<'a> {
    agent: ureq::Agent,
    store: &'a Mutex<Store>,
    stop: &'a AtomicBool,
    bytes: &'a AtomicU64,
}

impl Download<'_> {
    fn fetch(&self, file: &File) -> Result<(), String> {
        if self.has(file) {
            self.bytes.fetch_add(file.size.unwrap_or(0), Relaxed);
            return Ok(());
        }
        let mut tried = 0;
        loop {
            match self.try_fetch(file) {
                Err(why) if tried + 1 < TRIES && !self.stop.load(Relaxed) => {
                    tried += 1;
                    eprintln!("Game files: {why}, again");
                    std::thread::sleep(Duration::from_secs(tried as u64));
                }
                done => return done,
            }
        }
    }

    fn has(&self, file: &File) -> bool {
        let Some(path) = &file.path else {
            return held(self.store).has.contains_key(&file.sha1);
        };
        let length = path.metadata().map(|m| m.len());
        let right = |length| file.size.is_none_or(|size| size == length);
        length.is_ok_and(right) && fs::read(path).is_ok_and(|bytes| hash(&bytes) == file.sha1)
    }

    fn try_fetch(&self, file: &File) -> Result<(), String> {
        let mut came = 0;
        let done = self.read(file, &mut came);
        if done.is_err() {
            self.bytes.fetch_sub(came, Relaxed);
        }
        done
    }

    fn read(&self, file: &File, came: &mut u64) -> Result<(), String> {
        let host = file.url.split('/').nth(2).unwrap_or_default();
        let answer = self.agent.get(&file.url).call().map_err(|e| match e {
            ureq::Error::Status(status, _) => format!("{host}: {status}"),
            ureq::Error::Transport(why) => format!("{host}: {}", why.kind()),
        })?;
        let most = file.size.unwrap_or(1 << 24);
        let mut reader = answer.into_reader().take(most + 1);
        let (mut all, mut piece) = (Vec::new(), vec![0; PIECE]);
        loop {
            if self.stop.load(Relaxed) {
                return Err("stopped".into());
            }
            let read = reader
                .read(&mut piece)
                .map_err(|e| format!("{host}: {e}"))?;
            if read == 0 {
                break;
            }
            all.extend_from_slice(&piece[..read]);
            *came += read as u64;
            self.bytes.fetch_add(read as u64, Relaxed);
        }
        if hash(&all) != file.sha1 {
            return Err(format!("{host}: not the file it should be"));
        }
        let Some(path) = &file.path else {
            let added = held(self.store).add(&file.sha1, &all);
            return added.map_err(|e| format!("the download: {e}"));
        };
        let part = path.with_extension("part");
        fs::write(&part, &all)
            .and_then(|()| fs::rename(&part, path))
            .map_err(|e| format!("{}: {e}", path.display()))
    }
}

fn hash(bytes: &[u8]) -> String {
    let hash = Sha1::digest(bytes);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The files, some at a time; `moved` says how many bytes have come and whether to go on.
fn fetch_all(
    files: &[File],
    store: &Mutex<Store>,
    moved: &dyn Fn(u64) -> bool,
) -> Result<(), String> {
    let (stop, bytes, next) = (
        AtomicBool::new(false),
        AtomicU64::new(0),
        AtomicUsize::new(0),
    );
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(30))
        .max_idle_connections_per_host(WORKERS)
        .user_agent(&format!("Horizon/{}", horizon_core::release::VERSION))
        .build();
    let download = Download {
        agent,
        store,
        stop: &stop,
        bytes: &bytes,
    };
    let work = || {
        while let Some(file) = files.get(next.fetch_add(1, Relaxed)) {
            if stop.load(Relaxed) {
                return Ok(());
            }
            download.fetch(file).inspect_err(|_| {
                stop.store(true, Relaxed);
            })?;
        }
        Ok(())
    };
    std::thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS.min(files.len()))
            .map(|_| scope.spawn(work))
            .collect();
        let mut wanted = true;
        while workers.iter().any(|worker| !worker.is_finished()) {
            wanted &= moved(bytes.load(Relaxed));
            if !wanted {
                stop.store(true, Relaxed);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        // The first reason: the others stopped for it.
        let why = workers.into_iter().map(|worker| match worker.join() {
            Ok(done) => done,
            Err(_) => Err("a download thread ended".into()),
        });
        let failed: Vec<String> = why.filter_map(Result::err).collect();
        let first = failed.iter().find(|why| *why != "stopped");
        match first.or(failed.first()) {
            Some(why) => Err(why.clone()),
            None if !wanted => Err("stopped".into()),
            None => Ok(()),
        }
    })
}

fn json(path: &Path) -> Result<Value, String> {
    let told = |e: String| format!("{}: {e}", path.display());
    let bytes = fs::read(path).map_err(|e| told(e.to_string()))?;
    serde_json::from_slice(&bytes).map_err(|e| told(e.to_string()))
}

/// Downloads and prepares the files. `moved` gets the bytes that came and those there are, the same once
/// only the preparing is left, and says whether to go on.
pub fn get(
    missing: &Missing,
    mojang: &Mojang,
    moved: &dyn Fn(u64, u64) -> bool,
) -> Result<(), String> {
    if !missing.tables.is_file() {
        return Err(format!("{}: not there", missing.tables.display()));
    }
    let folder = missing.beside(".part");
    let told = |e: std::io::Error| format!("{}: {e}", folder.display());
    fs::create_dir_all(&folder).map_err(told)?;
    let store = Mutex::new(Store::open(&folder.join("objects")).map_err(told)?);
    let going = |_| moved(0, 0);
    let one = |file: File| fetch_all(std::slice::from_ref(&file), &store, &going);
    let file = |at: &Value, path: &Path| -> Result<File, String> {
        Ok(File {
            url: text(at, "url")?,
            path: Some(path.to_owned()),
            sha1: text(at, "sha1")?,
            size: at["size"].as_u64(),
        })
    };

    let version = folder.join("version.json");
    one(File {
        url: mojang.version.clone(),
        path: Some(version.clone()),
        sha1: mojang.version_sha1.clone(),
        size: None,
    })?;
    let listed = json(&version)?;
    let index = folder.join("index.json");
    one(file(&listed["assetIndex"], &index)?)?;
    let assets = assets(&json(&index)?)?;
    let jar = folder.join("client.jar");
    let client = file(&listed["downloads"]["client"], &jar)?;
    if client.sha1 != mojang.client_sha1 {
        return Err("another client jar than this version's".into());
    }

    let mut files = vec![client];
    // Two names can be one object.
    let objects: BTreeMap<&str, u64> = (assets.iter())
        .map(|(_, sha1, size)| (sha1.as_str(), *size))
        .collect();
    files.extend(objects.into_iter().map(|(sha1, size)| File {
        url: format!("{}/{}/{sha1}", mojang.objects, &sha1[..2]),
        path: None,
        sha1: sha1.to_owned(),
        size: Some(size),
    }));
    let all = files.iter().filter_map(|file| file.size).sum();
    fetch_all(&files, &store, &|bytes| moved(bytes.min(all), all))?;
    if !moved(all, all) {
        return Err("stopped".into());
    }

    let ready = missing.beside(".ready");
    remove(&ready)?;
    let sources = Sources {
        facts: &missing.tables,
        client_jar: &jar,
        asset_index: &index,
        assets_dir: Some(&folder),
    };
    let log = |line: &str| eprintln!("Game files: {line}");
    facts::assemble_tables(&sources, &ready, &log, &|_| {})?;
    pack(&missing.resources, &ready, &jar, &assets, &store)?;
    drop(store);
    if !moved(all, all) {
        return Err("stopped".into());
    }
    let told = |e: std::io::Error| format!("{}: {e}", missing.resources.display());
    if missing.resources.exists() {
        // An unfinished copy of the player's own is theirs to delete.
        let seconds = super::microsoft::now();
        let aside = missing.beside(&format!(".unfinished-{seconds}"));
        fs::rename(&missing.resources, aside).map_err(told)?;
    }
    fs::rename(&ready, &missing.resources).map_err(told)?;
    prepared_files::made(&missing.resources);
    if let Err(why) = remove(&folder) {
        eprintln!("Game files: the download stays: {why}");
    }
    Ok(())
}

/// Where a packed file comes from.
enum From<'a> {
    /// The client jar's file of this name.
    Jar(String),
    Object(&'a str),
}

/// The sounds, beside [`prepared_files::FILE_NAME`]: the game reads that one whole as it starts.
pub const SOUNDS: &str = "horizon-sounds.bin";

/// Writes the two packs of `resources` into `ready`, which takes its place.
fn pack(
    resources: &Path,
    ready: &Path,
    jar: &Path,
    assets: &[(String, String, u64)],
    store: &Mutex<Store>,
) -> Result<(), String> {
    const TEMPLATES: &str = "data/minecraft/structure/";
    let told = |e: String| format!("{}: {e}", ready.display());
    let io = |e: std::io::Error| told(e.to_string());
    let opened = fs::File::open(jar).map_err(io)?;
    let mut jar = zip::ZipArchive::new(opened).map_err(|e| told(e.to_string()))?;
    let mut files = BTreeMap::new();
    for i in 0..jar.len() {
        let member = jar.by_index_raw(i).map_err(|e| told(e.to_string()))?;
        let name = member.name().map_err(|e| told(e.to_string()))?;
        let (name, size) = (name.as_ref(), member.size());
        if member.is_dir() || !(name.starts_with("assets/") || name.starts_with("data/")) {
            continue;
        }
        if let Some(template) = name.strip_prefix(TEMPLATES).filter(|t| t.ends_with(".nbt")) {
            let copy = format!("worldgen/structure/minecraft/{template}");
            files.insert(copy, (size, From::Jar(name.to_owned())));
        }
        files.insert(name.to_owned(), (size, From::Jar(name.to_owned())));
    }
    for (name, sha1, size) in assets {
        if horizon_prepare::indexed(name) {
            files.insert(format!("assets/{name}"), (*size, From::Object(sha1)));
        }
    }

    // The game compares it with the folder's canonical name, which this one has only later.
    let parent = resources.parent().unwrap_or(Path::new("/"));
    let root = fs::canonicalize(parent).map_err(io)?;
    let root = root.join(resources.file_name().unwrap_or_default());
    let source = fs::read(ready.join("horizon-resources.json")).map_err(io)?;
    for (pack, sounds) in [(prepared_files::FILE_NAME, false), (SOUNDS, true)] {
        let listed: Vec<(String, u64)> = (files.iter())
            .filter(|(name, _)| name.ends_with(".ogg") == sounds)
            .map(|(name, (size, _))| (name.clone(), *size))
            .collect();
        let bytes = |name: &str| match &files[name].1 {
            From::Object(sha1) => held(store).read(sha1),
            From::Jar(member) => {
                let mut bytes = Vec::new();
                let member = jar.by_name(member).map_err(std::io::Error::other);
                member?.read_to_end(&mut bytes).map(|_| bytes)
            }
        };
        prepared_files::write_packed(&ready.join(pack), &root, &source, &listed, bytes)
            .map_err(|e| format!("{pack}: {e}"))?;
        eprintln!("Game files: {} in {pack}", listed.len());
    }
    // Whoever lists the folder above finds them there; what is in them, the title shows.
    for folder in ["assets", "data", "worldgen/structure"] {
        fs::create_dir_all(ready.join(folder)).map_err(io)?;
    }
    Ok(())
}

/// A folder and all in it. By their paths: `remove_dir_all` goes by descriptors, which no console has shown to
/// let a title do.
fn remove(folder: &Path) -> Result<(), String> {
    fn all(folder: &Path) -> std::io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                all(&entry.path())?;
            } else {
                fs::remove_file(entry.path())?;
            }
        }
        fs::remove_dir(folder)
    }
    match all(folder) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", folder.display()))
        }
        _ => Ok(()),
    }
}

/// The index's names, hashes and sizes. Its hashes and names become paths.
fn assets(index: &Value) -> Result<Vec<(String, String, u64)>, String> {
    let objects = index["objects"].as_object().ok_or("no objects")?;
    (objects.iter())
        .map(|(name, object)| {
            let sha1 = text(object, "hash")?;
            let size = object["size"].as_u64().ok_or("no size")?;
            let safe = name.split('/').all(|part| !matches!(part, "" | "." | ".."));
            let hex = sha1.len() == 40 && sha1.bytes().all(|b| b.is_ascii_hexdigit());
            if !safe || !hex || name.contains('\\') {
                return Err(format!("{name}: not a name it could have"));
            }
            Ok((name.clone(), sha1, size))
        })
        .collect()
}

#[cfg(test)]
mod tests;
