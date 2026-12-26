//! The profiles the console launcher starts the game as. A profile is a player name and a game folder: its
//! worlds, settings and packs. The first one's is the home itself, where a console without the launcher kept
//! everything; the others' are splitscreen's, `splitscreen/profiles/<name>`.
use crate::split_profiles::{store, valid_name};
use crate::{lang, offline_name};
use horizon_client_render::options_file::{OptionsFile, V};
use horizon_client_render::packs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::{fs, io};

const FOLDER: &str = "splitscreen/profiles";
/// The name last played, for the next start.
const LAST: &str = "horizon-launcher.txt";
const LAST_KEY: &str = "last:";
const PACKS: &str = "resourcepacks";
const OPTIONS: &str = "options.txt";

static HOME: OnceLock<PathBuf> = OnceLock::new();

/// The launcher chose this start's profile from `home`.
pub fn share(home: &Path) {
    let _ = HOME.set(home.to_owned());
}

/// Where the profiles are, when the launcher started the game: splitscreen's players are among them.
pub fn shared() -> Option<&'static Path> {
    HOME.get().map(PathBuf::as_path)
}

/// The first profile's name, for splitscreen's list, when the launcher started the game.
pub fn shared_first() -> Option<String> {
    offline_name::kept(shared()?)
}

/// Where the packs a player copies to the console go.
pub fn packs_folder(home: &Path) -> PathBuf {
    home.join(PACKS)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Profile {
    pub name: String,
    pub folder: PathBuf,
    pub worlds: usize,
}

impl Profile {
    fn read(name: String, folder: PathBuf) -> Self {
        let worlds = fs::read_dir(folder.join("saves"))
            .into_iter()
            .flatten()
            .flatten()
            .filter(|world| world.path().join("level.dat").is_file())
            .count();
        Self {
            name,
            folder,
            worlds,
        }
    }
}

/// The first profile, then the others by name.
pub fn list(home: &Path) -> io::Result<Vec<Profile>> {
    // Played before there was a launcher: that player is the first profile.
    let first = offline_name::kept(home).or_else(|| {
        (home.join(OPTIONS).exists() || home.join("saves").exists())
            .then(|| offline_name::load_or_create(home))
    });
    let root = home.join(FOLDER);
    let others = store::names(&root)?;
    let mut all = Vec::with_capacity(others.len() + 1);
    // Splitscreen makes a folder for the first one's name when it joins another's world: only its settings.
    let others = others
        .into_iter()
        .filter(|name| !(first.as_ref()).is_some_and(|first| first.eq_ignore_ascii_case(name)));
    let others: Vec<_> = others
        .map(|name| {
            let folder = root.join(&name);
            Profile::read(name, folder)
        })
        .collect();
    all.extend(first.map(|name| Profile::read(name, home.to_owned())));
    all.extend(others);
    Ok(all)
}

/// The profiles besides `itself`, when `name` can be one more's.
fn free(home: &Path, name: &str, itself: Option<&Profile>) -> io::Result<Vec<Profile>> {
    let refused = |key: &str| io::Error::new(io::ErrorKind::InvalidInput, lang::tr(key, &[&name]));
    if !valid_name(name) {
        return Err(refused("horizon.console.name.invalid"));
    }
    let mut all = list(home)?;
    all.retain(|p| Some(&p.folder) != itself.map(|p| &p.folder));
    if all.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        return Err(refused("horizon.console.name.taken"));
    }
    Ok(all)
}

/// Another name for a profile. Its worlds know their player by name: the next time each opens, what was
/// the old one's becomes the new one's (`offline_name::former`).
pub fn rename(home: &Path, profile: &Profile, name: &str) -> io::Result<()> {
    if name == profile.name {
        return Ok(());
    }
    free(home, name, Some(profile))?;
    name_it(home, profile, name)
}

fn name_it(home: &Path, profile: &Profile, name: &str) -> io::Result<()> {
    let mut folder = profile.folder.clone();
    if removable(home, profile) {
        folder.set_file_name(name);
        let same = name.eq_ignore_ascii_case(&profile.name);
        // A removed profile's, which still has its worlds.
        if !same && folder.exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                lang::tr("horizon.console.name.taken", &[&name]),
            ));
        }
        fs::rename(&profile.folder, &folder)?;
    }
    offline_name::rename(&folder, &profile.name, name)
}

/// The profile of an account: the one of its name, else `profile`, which gets the name, else a new one. In its
/// worlds what was the offline player's becomes the account's.
pub fn attach(home: &Path, profile: Option<&Profile>, account: &str) -> io::Result<()> {
    let all = list(home)?;
    let own = all.iter().find(|p| p.name.eq_ignore_ascii_case(account));
    // Nor can it have the name of a removed one, which comes back instead.
    let profile = profile.filter(|_| !home.join(FOLDER).join(account).exists());
    match own.or(profile) {
        Some(profile) => {
            free(home, account, Some(profile))?;
            name_it(home, profile, account)
        }
        None => create(home, account, all.first()),
    }
}

/// Makes the profile `name`, with the settings of `like`. One removed before comes back as it was.
pub fn create(home: &Path, name: &str, like: Option<&Profile>) -> io::Result<()> {
    let all = free(home, name, None)?;
    let folder = if all.is_empty() {
        home.to_owned()
    } else {
        store::restore(&home.join(FOLDER), name)?;
        home.join(FOLDER).join(name)
    };
    if offline_name::kept(&folder).as_deref() != Some(name) {
        offline_name::keep(&folder, name)?;
    }
    if let Some(like) = like.filter(|_| !folder.join(OPTIONS).exists()) {
        copy_settings(&like.folder, &folder)?;
    }
    Ok(())
}

/// `options.txt` and Horizon's own settings beside it; the packs stay behind, so none is on.
fn copy_settings(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let settings = name.to_str().is_some_and(|name| {
            name.starts_with("horizon-")
                && name.ends_with(".txt")
                && ![offline_name::FILE, LAST].contains(&name)
        });
        if settings && entry.file_type()?.is_file() {
            fs::copy(entry.path(), to.join(name))?;
        }
    }
    let mut options = options(from)?;
    options.set("resourcePacks", V::List(Vec::new()));
    options.set("incompatibleResourcePacks", V::List(Vec::new()));
    fs::write(to.join(OPTIONS), options.serialize())
}

/// Takes a profile off the list; its folder stays. The first one's is the home, so it can't go.
pub fn remove(home: &Path, profile: &Profile) -> io::Result<()> {
    store::hide(&home.join(FOLDER), &profile.name)
}

pub fn removable(home: &Path, profile: &Profile) -> bool {
    profile.folder != home
}

/// The language of whoever played last.
pub fn language(home: &Path) -> String {
    let last = last(home).map(|name| home.join(FOLDER).join(name));
    let folder = last.filter(|folder| folder.join(OPTIONS).exists());
    let options = options(folder.as_deref().unwrap_or(home));
    options.unwrap_or_default().string("lang")
}

pub fn last(home: &Path) -> Option<String> {
    let text = fs::read_to_string(home.join(LAST)).ok()?;
    text.lines()
        .find_map(|line| line.trim().strip_prefix(LAST_KEY))
        .map(str::to_owned)
}

pub fn keep_last(home: &Path, name: &str) -> io::Result<()> {
    fs::write(home.join(LAST), format!("{LAST_KEY}{name}\n"))
}

/// A resource pack a profile can have.
#[derive(Clone, Debug, PartialEq)]
pub struct Pack {
    /// Its name in `options.txt`.
    pub id: String,
    pub name: String,
    pub on: bool,
    /// Its zip or folder.
    pub path: PathBuf,
    /// It is in the home's folder only: turning it on copies it.
    from: Option<PathBuf>,
}

fn options(folder: &Path) -> io::Result<OptionsFile> {
    match fs::read_to_string(folder.join(OPTIONS)) {
        Ok(text) => Ok(OptionsFile::parse(&text)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(OptionsFile::default()),
        Err(e) => Err(e),
    }
}

/// The packs in the profile's folder, and the zips in the home's, where a player copies them.
pub fn packs(home: &Path, profile: &Profile) -> io::Result<Vec<Pack>> {
    let on = options(&profile.folder)?.list("resourcePacks");
    let own = packs::folder(&profile.folder.join(PACKS), packs::RESOURCE_FORMAT);
    let shared = if profile.folder == home {
        Vec::new()
    } else {
        packs::folder(&home.join(PACKS), packs::RESOURCE_FORMAT)
    };
    let mut all: Vec<Pack> = Vec::new();
    for (pack, is_shared) in
        (own.into_iter().map(|p| (p, false))).chain(shared.into_iter().map(|p| (p, true)))
    {
        let from = match (&pack.source, is_shared) {
            (_, false) => None,
            (packs::Source::Zip(path), true) => Some(path.clone()),
            (_, true) => continue,
        };
        if all.iter().any(|known| known.id == pack.id) {
            continue;
        }
        let path = match pack.source {
            packs::Source::Dir(path) | packs::Source::Zip(path) => path,
            packs::Source::Opened(_) => continue,
        };
        let name = pack.id.trim_start_matches("file/");
        all.push(Pack {
            path,
            name: name.strip_suffix(".zip").unwrap_or(name).to_owned(),
            on: on.contains(&pack.id),
            id: pack.id,
            from,
        });
    }
    all.sort_by_key(|pack| pack.name.to_lowercase());
    Ok(all)
}

/// Turns a pack on, above the others, or off.
pub fn switch_pack(profile: &Profile, pack: &Pack) -> io::Result<()> {
    let mut options = options(&profile.folder)?;
    let mut on = options.list("resourcePacks");
    on.retain(|id| *id != pack.id);
    if !pack.on {
        if let Some(from) = &pack.from {
            let folder = profile.folder.join(PACKS);
            fs::create_dir_all(&folder)?;
            // Under another name until it is whole: a copy cut short is no pack.
            let file = from.file_name().unwrap_or_default();
            let part = folder.join(".copying");
            fs::copy(from, &part)?;
            fs::rename(&part, folder.join(file))?;
        }
        on.push(pack.id.clone());
    }
    options.set("resourcePacks", V::List(on));
    fs::write(profile.folder.join(OPTIONS), options.serialize())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home(PathBuf);
    impl Home {
        fn new(name: &str) -> Self {
            let home =
                std::env::temp_dir().join(format!("hz-console-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&home);
            fs::create_dir_all(&home).unwrap();
            Self(home)
        }
        fn world(&self, folder: &str, name: &str) {
            let world = self.0.join(folder).join("saves").join(name);
            fs::create_dir_all(&world).unwrap();
            fs::write(world.join("level.dat"), b"").unwrap();
        }
        fn names(&self) -> Vec<(String, usize)> {
            let all = list(&self.0).unwrap().into_iter();
            all.map(|p| (p.name, p.worlds)).collect()
        }
    }
    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn the_worlds_from_before_the_launcher_are_the_first_profiles() {
        let home = Home::new("first");
        assert!(list(&home.0).unwrap().is_empty());
        fs::write(home.0.join(offline_name::FILE), "name:Player12345\n").unwrap();
        fs::write(
            home.0.join(OPTIONS),
            "lang:tr_tr\nresourcePacks:[\"file/a.zip\"]\n",
        )
        .unwrap();
        fs::write(home.0.join("horizon-graphics.txt"), "upscaling:quality\n").unwrap();
        home.world("", "old");
        let first = list(&home.0).unwrap().remove(0);
        assert_eq!((first.name.as_str(), first.worlds), ("Player12345", 1));
        assert_eq!(first.folder, home.0);
        assert!(!removable(&home.0, &first));

        create(&home.0, "Ayse", Some(&first)).unwrap();
        let ayse = list(&home.0).unwrap().remove(1);
        assert_eq!(ayse.folder, home.0.join("splitscreen/profiles/Ayse"));
        // Its settings are the first one's, its worlds and packs its own.
        assert_eq!(options(&ayse.folder).unwrap().string("lang"), "tr_tr");
        assert!(
            options(&ayse.folder)
                .unwrap()
                .list("resourcePacks")
                .is_empty()
        );
        assert!(ayse.folder.join("horizon-graphics.txt").exists());
        assert_eq!(offline_name::kept(&ayse.folder).as_deref(), Some("Ayse"));
        assert_eq!(
            home.names(),
            [("Player12345".into(), 1), ("Ayse".into(), 0)]
        );
        for taken in ["ayse", "PLAYER12345", "a", "a b c", "../up"] {
            assert!(create(&home.0, taken, None).is_err(), "{taken}");
        }
    }

    #[test]
    fn a_removed_profile_comes_back_with_its_worlds() {
        let home = Home::new("remove");
        // With nothing there yet, the first one made has the home.
        create(&home.0, "Can", None).unwrap();
        assert_eq!(list(&home.0).unwrap()[0].folder, home.0);
        create(&home.0, "Ece", None).unwrap();
        home.world("splitscreen/profiles/Ece", "ev");
        let ece = list(&home.0).unwrap().remove(1);
        remove(&home.0, &ece).unwrap();
        assert_eq!(home.names(), [("Can".into(), 0)]);
        create(&home.0, "Ece", None).unwrap();
        assert_eq!(home.names(), [("Can".into(), 0), ("Ece".into(), 1)]);
        // Splitscreen's folder for the first one's name is not a second profile.
        store::restore(&home.0.join(FOLDER), "Can").unwrap();
        assert_eq!(home.names().len(), 2);
        fs::remove_dir_all(home.0.join(FOLDER).join("Can")).unwrap();
        // Another name: the same worlds, which are told whose they were.
        let all = list(&home.0).unwrap();
        assert!(rename(&home.0, &all[1], "can").is_err());
        rename(&home.0, &all[1], "Elif").unwrap();
        rename(&home.0, &all[0], "Cem").unwrap();
        assert_eq!(home.names(), [("Cem".into(), 0), ("Elif".into(), 1)]);
        let elif = home.0.join("splitscreen/profiles/Elif");
        assert_eq!(offline_name::former(&elif).as_deref(), Some("Ece"));
        assert_eq!(offline_name::former(&home.0).as_deref(), Some("Can"));
        keep_last(&home.0, "Ece").unwrap();
        assert_eq!(last(&home.0).as_deref(), Some("Ece"));
    }

    #[test]
    fn a_pack_of_the_home_is_copied_to_the_profile_that_turns_it_on() {
        let home = Home::new("packs");
        create(&home.0, "Can", None).unwrap();
        create(&home.0, "Ece", None).unwrap();
        fs::create_dir_all(home.0.join(PACKS)).unwrap();
        let mut zip =
            zip::ZipWriter::new(fs::File::create(home.0.join(PACKS).join("Blue.zip")).unwrap());
        zip.start_file("pack.mcmeta", zip::write::SimpleFileOptions::default())
            .unwrap();
        let meta = br#"{"pack":{"description":"x","min_format":1,"max_format":999}}"#;
        io::Write::write_all(&mut zip, meta).unwrap();
        zip.finish().unwrap();

        let ece = list(&home.0).unwrap().remove(1);
        let shown = |p: &Profile| -> Vec<(String, bool)> {
            let all = packs(&home.0, p).unwrap().into_iter();
            all.map(|p| (p.name, p.on)).collect()
        };
        assert_eq!(shown(&ece), [("Blue".into(), false)]);
        switch_pack(&ece, &packs(&home.0, &ece).unwrap()[0]).unwrap();
        assert_eq!(shown(&ece), [("Blue".into(), true)]);
        assert!(ece.folder.join("resourcepacks/Blue.zip").exists());
        assert_eq!(
            options(&ece.folder).unwrap().list("resourcePacks"),
            ["file/Blue.zip"]
        );
        switch_pack(&ece, &packs(&home.0, &ece).unwrap()[0]).unwrap();
        assert_eq!(shown(&ece), [("Blue".into(), false)]);
    }
}
