//! Reads the game's files while the launcher waits for the player, so that a start after the console was off
//! finds them in memory as a second start does. The bytes are dropped: the system keeps what it read.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Instant;

const READERS: usize = 4;
/// What is read of a file at a time.
const PIECE: usize = 1 << 20;

/// Reads for a start from `resources` with the caches of a profile's `folder`, on threads of its own. It goes on
/// when the game starts: what is left then is what the game is about to read.
pub fn read(resources: PathBuf, folder: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("Read ahead".into())
        .spawn(move || {
            horizon_threads::idle_current();
            for (what, files) in steps(&resources, &folder) {
                let started = Instant::now();
                let bytes = read_all(&files);
                eprintln!(
                    "Read ahead, {what}: {} files, {} MB in {} ms",
                    files.len(),
                    bytes >> 20,
                    started.elapsed().as_millis()
                );
            }
        });
    if let Err(e) = spawned {
        eprintln!("Nothing is read ahead: {e}");
    }
}

/// The files, those every start reads first.
fn steps(resources: &Path, folder: &Path) -> Vec<(&'static str, Vec<PathBuf>)> {
    let cache = folder.join(".horizon-cache");
    let mirrors = cache.join("mod-content");
    let mut tables = Vec::new();
    // `horizon-data.bin` is one of them, with nearly all the small files.
    list(resources, false, &mut tables);
    tables.retain(|path| !path.ends_with(super::game_files::SOUNDS));
    list(&resources.join("worldgen"), false, &mut tables);
    let mut kept = Vec::new();
    list(&cache, true, &mut kept);
    let mut steps = vec![("tables", tables), ("caches", kept)];
    if mirrors.is_dir() {
        // Mods' files lie over the game's own folder, whose data is then read file by file.
        let mut data = Vec::new();
        for part in ["data", "worldgen"] {
            list(&resources.join(part), true, &mut data);
        }
        steps.push(("data for mods", data));
    }
    steps
}

/// The files of `folder`, and of the folders in it if `deep`. Links aren't followed: what they lead to is
/// the game's own.
fn list(folder: &Path, deep: bool, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        match entry.file_type() {
            Ok(kind) if kind.is_file() => files.push(entry.path()),
            Ok(kind) if kind.is_dir() && deep => list(&entry.path(), deep, files),
            _ => {}
        }
    }
}

/// How many bytes there were. A file that can't be read is the game's to complain about.
fn read_all(files: &[PathBuf]) -> u64 {
    let (next, bytes) = (AtomicUsize::new(0), AtomicU64::new(0));
    std::thread::scope(|scope| {
        for _ in 0..READERS {
            scope.spawn(|| {
                let mut piece = vec![0; PIECE];
                while let Some(path) = files.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let Ok(mut file) = std::fs::File::open(path) else {
                        continue;
                    };
                    while let Ok(read @ 1..) = file.read(&mut piece) {
                        bytes.fetch_add(read as u64, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    bytes.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_with_mods_has_its_data_read_too_and_never_the_sounds() {
        let home = std::env::temp_dir().join(format!("horizon-ahead-{}", std::process::id()));
        let (game, profile) = (home.join("game"), home.join("profile"));
        let write = |path: PathBuf| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, [7; 10]).unwrap();
        };
        write(game.join("items.json"));
        write(game.join("worldgen/biomes.json"));
        write(game.join("data/minecraft/recipe/stick.json"));
        write(game.join("assets/minecraft/sounds/dig.ogg"));
        write(profile.join(".horizon-cache/registry.bin"));
        let read = || -> Vec<(&str, u64)> {
            let steps = steps(&game, &profile).into_iter();
            steps
                .map(|(what, files)| (what, read_all(&files)))
                .collect()
        };
        assert_eq!(read(), [("tables", 20), ("caches", 10)]);
        write(profile.join(".horizon-cache/mod-content/1/items.json"));
        assert_eq!(
            read(),
            [("tables", 20), ("caches", 20), ("data for mods", 20)]
        );
        std::fs::remove_dir_all(home).unwrap();
    }
}
