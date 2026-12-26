//! Horizon's mod registry, as its launcher reads it (`launcher/src/browser/horizon/list.rs`): the signed list, by
//! the keys this build has, pins the index, and the game folder gets the index with that pin.
use horizon_addresses::DIST_BASES;
use horizon_platform::hooks::Hooks;
use horizon_platform::mod_package::index::record::{self, Pin, Record};
use horizon_release_sign::dist::{self, Body, Kind};
use horizon_release_sign::dist_store::{self, Anchor};
use std::io::Read;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a list is as good as a new one.
const FRESH: Duration = Duration::from_secs(600);

pub struct Registry;

impl Hooks for Registry {
    fn refresh_registry(&self, records: &Path, folder: &Path) -> Option<Result<(), String>> {
        Some(refresh(records, folder))
    }
}

fn refresh(records: &Path, folder: &Path) -> Result<(), String> {
    static REFRESHED: Mutex<Option<Instant>> = Mutex::new(None);
    let mut refreshed = REFRESHED.lock().unwrap_or_else(|e| e.into_inner());
    let anchor = Anchor::built_in();
    dist_store::private_dir(records, &anchor)?;
    if refreshed.is_none_or(|at| at.elapsed() >= FRESH) {
        let bases: Vec<String> = DIST_BASES.iter().map(|base| (*base).to_owned()).collect();
        let answer = dist_store::refresh(records, &anchor, &bases, fetch)?;
        for (kind, why) in answer
            .snapshot
            .refused
            .iter()
            .chain(&answer.snapshot.failed)
        {
            eprintln!("Registry: {kind:?}: {why}");
        }
        *refreshed = Some(Instant::now());
    }
    let snapshot = dist_store::snapshot(records, &anchor)?;
    let list = match snapshot.list(Kind::Registry) {
        Ok(list) => list,
        Err(why) => {
            // Taken back since: the game must not go on with the copy it has.
            record::clear(folder)?;
            return Err(why);
        }
    };
    let Body::Registry(registry) = &list.body else {
        return Err("the registry's list is another one".into());
    };
    let pin = Pin {
        sha256: registry.index.sha256.clone(),
        size: registry.index.size,
    };
    let kept = record::read(folder, Some(&pin));
    let index = match kept {
        Ok(index) => index.into_bytes(),
        Err(_) => index(&registry.bases, &pin)?,
    };
    let record = Record {
        epoch: list.epoch,
        seq: list.seq,
        index: pin,
    };
    record::store(folder, &record, &index)
}

/// The index from the first base that has the pinned one.
fn index(bases: &[String], pin: &Pin) -> Result<Vec<u8>, String> {
    if pin.size > record::MAX_INDEX {
        return Err("the registry's index is too large".into());
    }
    let mut why = "the registry's list names no base".to_owned();
    for base in bases {
        match fetch(&dist::fill(base, "objects", &pin.sha256), pin.size as usize) {
            Ok(index) if horizon_release_sign::sha256_hex(&index) == pin.sha256 => {
                return Ok(index);
            }
            Ok(_) => why = format!("{base} has another index"),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// The body at `url`, one byte past `cap` at most: the callers refuse one that long.
fn fetch(url: &str, cap: usize) -> Result<Vec<u8>, String> {
    let agent = ureq::AgentBuilder::new()
        .https_only(true)
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(20))
        .user_agent(concat!(
            "canersin/prospero-horizon/",
            env!("CARGO_PKG_VERSION")
        ))
        .build();
    let answer = agent.get(url).call().map_err(|e| e.to_string())?;
    let mut body = Vec::new();
    let mut reader = answer.into_reader().take(cap as u64 + 1);
    reader.read_to_end(&mut body).map_err(|e| e.to_string())?;
    Ok(body)
}
