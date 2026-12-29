//! The launcher of a console title, where the game is all that starts (docs/ps5.md, "Profiles"): a screen
//! before the game to choose who plays. It keeps the profiles ([`profiles`]) and is drawn in Horizon's
//! design language. Every button does something here, so it works with a controller alone.
use crate::gamepad::{Button, MenuJob, PadSettings};
use crate::hud::pictures::Picture;
use crate::lang;
use crate::multiplayer;
use crate::no_resources::wrap;
use crate::osk::{Keyboard, Output};
use crate::pad_glyph::{Glyph, Glyphs};
use crate::title::{self, WorldEntry};
use crate::ui_theme::{self, Face, Ui, color};
use horizon_assets::resource_source::ResourceSource;
use horizon_protocol::servers::{self, ServerEntry};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant, SystemTime};

pub mod accounts;
pub mod ahead;
mod gallery;
pub mod game_files;
mod looks;
mod microsoft;
mod motion;
pub mod profiles;
mod qr;
mod shelf;
mod view;
use accounts::Account;
use gallery::{Art, Gallery};
use game_files::{Missing, Mojang};
use looks::Look;
use microsoft::{Code, Refusal, Services};
pub use motion::Feel;
use motion::Motion;
use profiles::Profile;
use shelf::{Item, Kind, Offer};
use view::{Area, Spot};

/// A picture of a world larger than its icon, in its folder: the game takes one each time it is played.
pub const VIEW: &str = "horizon-view.png";
/// How many rows the triggers go.
const LEAP: usize = 8;
/// How many skins are side by side.
const COLUMNS: usize = 8;
/// The bytes between two looks at how a download goes.
const STEP: u64 = 100_000;
/// The same for the game's files, which are many times a pack.
const GAME_STEP: u64 = 1_000_000;
/// The least time between two pictures of what moves: less than a screen's 60th, which the loop would miss.
const FRAME: Duration = Duration::from_millis(12);
/// How many letters a search or a server's address has.
const WORDS_MAX: usize = 100;
/// A player name's length (`split_profiles::valid_name`).
const NAME_MAX: usize = 16;
#[derive(Clone, Debug, PartialEq)]
enum Page {
    /// The profile in [`Launcher::place`], or a new one: where it was left, and what it has.
    Home,
    /// Its name and account.
    Edit(Profile),
    /// Its worlds, to start in one.
    Worlds(Profile),
    /// Its saved servers, below the way to any other.
    Servers(Profile),
    /// The address of that one.
    Address(Profile, String, Keyboard),
    /// What the profile has of a kind, below the way to get more.
    Shelf(Profile, Kind, Vec<Item>),
    /// What there is to get, once it is known, for the words searched for.
    Store(Profile, Kind, String, Option<Vec<Offer>>),
    /// Those words.
    Find(Profile, Kind, String, Keyboard),
    /// Getting one: how many bytes have come.
    Getting(Profile, Kind, Offer, u64),
    /// The name of a new profile, or another for this one.
    Name(Option<Profile>, String, Keyboard),
    Remove(Profile),
    /// The skins to choose from, after the way to a player's by name.
    Skins(Profile, Vec<Look>),
    /// That name.
    FindSkin(Profile, String, Keyboard),
    /// Signing in to Microsoft, for this profile or one of the account's name. The code comes after a moment.
    SignIn(Option<Profile>, Option<Code>),
    /// Getting this one's account ready to play.
    Starting(Profile),
    /// Getting the game's files: how many bytes have come, of how many once that is known.
    Game(u64, u64),
}

/// What a thread that asks the services tells.
enum Told {
    Offers(Vec<Offer>),
    Moved(u64),
    /// The [`Item::id`] of what was got.
    Got(String),
    Failed(String),
    Skin(Look),
    Code(Code),
    Account(Box<Account>),
    Refused(Refusal),
    Game(u64, u64),
    /// The game's files are there.
    Ready,
}

/// Such a thread, which gives up once this is dropped.
struct Asking {
    told: Receiver<Told>,
    _wanted: Arc<()>,
}

impl Asking {
    fn new(ask: impl FnOnce(&dyn Fn(Told), &dyn Fn() -> bool) + Send + 'static) -> Self {
        let (tell, told) = channel();
        let wanted = Arc::new(());
        let still: Weak<()> = Arc::downgrade(&wanted);
        std::thread::spawn(move || {
            let tell = |what| drop(tell.send(what));
            ask(&tell, &|| still.strong_count() > 0);
        });
        Self {
            told,
            _wanted: wanted,
        }
    }
}

/// What a row of a profile's own page does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Edit {
    Rename,
    SignIn,
    SignOut,
    Remove,
}

/// Where the home page leads.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Go {
    /// The game's files, before anything can be played.
    Game,
    /// The last world.
    Continue,
    /// The game's title screen.
    Play,
    Worlds,
    Servers,
    Shelf(Kind),
    Skin,
    Edit,
    New,
    SignIn,
}

impl Go {
    /// The home page has large buttons, and tiles below them.
    fn is_tile(self) -> bool {
        matches!(self, Go::Worlds | Go::Servers | Go::Shelf(_) | Go::Edit)
    }
}

/// Where a game begins, instead of its title screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Goal {
    /// The world's folder.
    World(String),
    /// The server's address.
    Server(String),
}

pub struct Launcher {
    home: PathBuf,
    profiles: Vec<Profile>,
    /// What each of them has.
    has: Vec<Has>,
    /// The one the home page shows; after the last, a new one.
    place: usize,
    page: Page,
    focus: usize,
    /// Why the last thing asked for wasn't done.
    refused: Option<String>,
    pub glyphs: Glyphs,
    accounts: Vec<Account>,
    services: Services,
    asking: Option<Asking>,
    /// The offers a download began from, and its place among them.
    searched: Option<(String, Vec<Offer>, usize)>,
    goal: Option<Goal>,
    /// The game's own files, for its pictures and skins.
    game: Option<ResourceSource>,
    missing: Option<Missing>,
    mojang: Result<Mojang, String>,
    gallery: Gallery,
    shades: [Arc<Picture>; 2],
    motion: Motion,
    /// How the shown profile wants its controller, from its game's own options.
    pad: PadSettings,
    drawn: Instant,
    /// What a pointer can press, as last drawn.
    spots: Vec<(Area, Spot)>,
}

/// What a profile has, read once: it is drawn at every move.
#[derive(Default)]
struct Has {
    /// Those that open without a question, the last played first.
    worlds: Vec<WorldEntry>,
    servers: Vec<ServerEntry>,
    /// How many of each kind are on, and the picture of one.
    things: [(usize, Option<Art>); 3],
    look: Option<Look>,
}

impl Has {
    fn read(home: &Path, profile: &Profile, look: Option<Look>) -> Self {
        let saves = profile.folder.join("saves");
        let mut worlds = title::list_worlds(&saves);
        worlds.retain(WorldEntry::opens_at_once);
        // A shelf that can't be read says why on its own page.
        let things = |kind| {
            let items = shelf::items(home, profile, kind).unwrap_or_default();
            let on = items.iter().filter(|item| item.on);
            let shown = on.clone().next().or(items.first());
            (on.count(), shown.map(|item| item.art.clone()))
        };
        Self {
            worlds,
            servers: servers::load(&multiplayer::servers_file(&saves)),
            things: Kind::ALL.map(things),
            look,
        }
    }
}

struct Row {
    label: String,
    detail: String,
    art: Option<Art>,
    /// The state of its switch, if it has one.
    on: Option<bool>,
}

impl Row {
    fn new(label: String, detail: String) -> Self {
        Self {
            label,
            detail,
            art: None,
            on: None,
        }
    }
}

/// The game about to start plays in the profile's skin.
pub fn wear(profile: &Profile) {
    looks::start(&profile.folder);
}

fn pad_settings(profile: &Profile) -> PadSettings {
    let text = std::fs::read_to_string(profile.folder.join(crate::gamepad::FILE));
    PadSettings::parse(&text.unwrap_or_default())
}

impl Launcher {
    /// `game` is where the game's own textures are.
    pub fn new(home: PathBuf, game: Option<ResourceSource>) -> std::io::Result<Self> {
        let mut launcher = Self {
            home,
            profiles: Vec::new(),
            has: Vec::new(),
            place: 0,
            page: Page::Home,
            focus: 0,
            refused: None,
            glyphs: Glyphs::default(),
            accounts: Vec::new(),
            services: Services::default(),
            asking: None,
            searched: None,
            goal: None,
            gallery: Gallery::new(game.clone()),
            shades: view::shades(),
            motion: Motion::new(),
            pad: PadSettings::default(),
            drawn: Instant::now(),
            game,
            missing: None,
            mojang: Mojang::pinned(),
            spots: Vec::new(),
        };
        let last = profiles::last(&launcher.home);
        launcher.show_profiles(last.as_deref())?;
        eprintln!(
            "Launcher: {} profiles, {} accounts, a client ID: {}",
            launcher.profiles.len(),
            launcher.accounts.len(),
            microsoft::client_id(&launcher.home).is_some()
        );
        accounts::renew_ahead(&launcher.home, &launcher.services);
        Ok(launcher)
    }

    /// On a console without the game's files: a player whose account owns the game gets them before playing.
    pub fn without_game(mut self, missing: Option<Missing>) -> Self {
        self.missing = missing;
        self
    }

    fn account(&self, profile: &Profile) -> Option<&Account> {
        let mut all = self.accounts.iter();
        all.find(|account| account.name.eq_ignore_ascii_case(&profile.name))
    }

    /// What was read or said since. Whether the screen changed, and the profile to play once it is ready.
    pub fn tick(&mut self) -> (bool, Option<Profile>) {
        let pictures = self.gallery.arrived();
        let refused = self.refused.is_some();
        let (changed, chosen) = self.listen();
        if changed && !refused && self.refused.is_some() {
            self.motion.feel(Feel::Refused);
        }
        // The landscape is never still.
        let moving = self.drawn.elapsed() >= FRAME;
        (pictures || changed || moving, chosen)
    }

    fn listen(&mut self) -> (bool, Option<Profile>) {
        let Some(asking) = &self.asking else {
            return (false, None);
        };
        let told = match asking.told.try_recv() {
            Ok(told) => told,
            Err(TryRecvError::Empty) => return (false, None),
            Err(TryRecvError::Disconnected) => Told::Refused(Refusal::Refused),
        };
        match (told, self.page.clone()) {
            (Told::Code(code), Page::SignIn(profile, _)) => {
                self.page = Page::SignIn(profile, Some(code));
                return (true, None);
            }
            (Told::Offers(offers), Page::Store(profile, kind, words, _)) => {
                self.page = Page::Store(profile, kind, words, Some(offers));
            }
            (Told::Moved(bytes), Page::Getting(profile, kind, offer, _)) => {
                self.page = Page::Getting(profile, kind, offer, bytes);
                return (true, None);
            }
            (Told::Game(bytes, all), Page::Game(..)) => {
                self.page = Page::Game(bytes, all);
                return (true, None);
            }
            (Told::Ready, Page::Game(..)) => self.game_ready(),
            (Told::Got(id), Page::Getting(profile, kind, ..)) => {
                self.open_shelf(profile, kind, Some(&id));
            }
            (Told::Skin(look), Page::Skins(profile, _)) => self.wear(&profile, &look),
            (Told::Failed(why), page) => {
                eprintln!("Not got: {why}");
                match page {
                    Page::Getting(..) | Page::Game(..) => self.back(),
                    Page::Store(profile, kind, words, _) => {
                        self.page = Page::Store(profile, kind, words, Some(Vec::new()));
                    }
                    _ => {}
                }
                self.refused = Some(lang::tr("horizon.console.failed", &[&why]));
            }
            (Told::Account(account), Page::SignIn(profile, _)) => {
                let kept = profiles::attach(&self.home, profile.as_ref(), &account.name)
                    .and_then(|()| accounts::save(&self.home, &account));
                self.home_page(Some(&account.name));
                if kept.is_err() {
                    self.attempt(kept);
                } else if self.missing.is_some() {
                    // What the player signed in for.
                    self.get_game();
                    return (true, None);
                }
            }
            (Told::Account(account), Page::Starting(mut profile)) => {
                if account.name != profile.name {
                    // It has another name since.
                    let renamed = profiles::attach(&self.home, Some(&profile), &account.name);
                    self.home_page(Some(&account.name));
                    let named = |p: &&Profile| p.name == account.name;
                    match self.profiles.iter().find(named).cloned() {
                        Some(new) if self.attempt(renamed) => profile = new,
                        _ => return (true, None),
                    }
                }
                self.asking = None;
                return (true, Some(self.play(profile)));
            }
            // The account played here before, and its worlds need no service.
            (
                Told::Refused(Refusal::Unreachable | Refusal::NoClientId),
                Page::Starting(profile),
            ) => {
                self.asking = None;
                return (true, Some(self.play(profile)));
            }
            (Told::Refused(why), page) => {
                eprintln!("Accounts: {why:?}");
                match page {
                    Page::Starting(profile) => self.home_page(Some(&profile.name)),
                    // The page itself says why, and can try again.
                    Page::SignIn(profile, _) => self.open(Page::SignIn(profile, None)),
                    _ => self.back(),
                }
                self.refused = Some(match why {
                    Refusal::NoClientId => {
                        let file = self.home.join(microsoft::CLIENT_ID);
                        lang::tr(why.key(), &[&file.display()])
                    }
                    _ => lang::get(why.key()),
                });
            }
            _ => {}
        }
        self.asking = None;
        (true, None)
    }

    fn sign_in(&mut self, profile: Option<Profile>) {
        self.open(Page::SignIn(profile, None));
        let (home, services) = (self.home.clone(), self.services.clone());
        self.asking = Some(Asking::new(move |tell, wanted| {
            let signed_in = || {
                let id = microsoft::client_id(&home).ok_or(Refusal::NoClientId)?;
                let code = microsoft::code(&services, &id)?;
                tell(Told::Code(code.clone()));
                microsoft::sign_in(&services, &id, &code, wanted)
            };
            match signed_in() {
                Ok(Some(account)) => tell(Told::Account(Box::new(account))),
                Ok(None) => {}
                Err(why) => tell(Told::Refused(why)),
            }
        }));
    }

    fn play(&self, profile: Profile) -> Profile {
        // Only where the next start begins: not worth keeping a player out for.
        let _ = profiles::keep_last(&self.home, &profile.name);
        profile
    }

    /// Where the player chose to begin.
    pub fn goal(&self) -> Option<&Goal> {
        self.goal.as_ref()
    }

    /// Mojang's files are for who owns the game, which signing in checks.
    fn get_game(&mut self) {
        if self.accounts.is_empty() {
            self.sign_in(self.profiles.get(self.place).cloned());
            return;
        }
        let Some(missing) = self.missing.clone() else {
            return;
        };
        self.open(Page::Game(0, 0));
        let mojang = self.mojang.clone();
        self.asking = Some(Asking::new(move |tell, wanted| {
            let told = std::cell::Cell::new((0, 0));
            let moved = |bytes: u64, all: u64| {
                // Not every piece: the screen is drawn again for each. The last one always.
                let step = (
                    if bytes == all {
                        u64::MAX
                    } else {
                        bytes / GAME_STEP
                    },
                    all,
                );
                if step != told.replace(step) {
                    tell(Told::Game(bytes, all));
                }
                wanted()
            };
            let got = mojang.and_then(|mojang| game_files::get(&missing, &mojang, &moved));
            tell(got.map_or_else(Told::Failed, |()| Told::Ready));
        }));
    }

    fn game_ready(&mut self) {
        let Some(missing) = self.missing.take() else {
            return;
        };
        let game = ResourceSource::directory(missing.resources().to_owned());
        let code = profiles::language(&self.home);
        lang::set(lang::Language::load(&[&game], &code));
        self.gallery = Gallery::new(Some(game.clone()));
        self.game = Some(game);
        let shown = self.profiles.get(self.place).map(|p| p.name.clone());
        self.home_page(shown.as_deref());
    }

    /// The profile, when it can play at once; an account may need a new token first.
    fn start(&mut self, profile: Profile, goal: Option<Goal>) -> Option<Profile> {
        if self.missing.is_some() {
            self.get_game();
            return None;
        }
        self.goal = goal;
        let Some(account) = self.account(&profile) else {
            return Some(self.play(profile));
        };
        let uuid = account.uuid.clone();
        self.open(Page::Starting(profile));
        let (home, services) = (self.home.clone(), self.services.clone());
        self.asking = Some(Asking::new(move |tell, _| {
            tell(match accounts::renewed(&home, &services, &uuid) {
                Ok(account) => Told::Account(Box::new(account)),
                Err(why) => Told::Refused(why),
            });
        }));
        None
    }

    fn show_profiles(&mut self, focus: Option<&str>) -> std::io::Result<()> {
        self.profiles = profiles::list(&self.home)?;
        self.accounts = accounts::list(&self.home);
        self.has = (self.profiles.iter())
            .map(|profile| self.read_has(profile))
            .collect();
        self.place = focus.and_then(|name| self.place_of(name)).unwrap_or(0);
        self.pad = (self.profiles.get(self.place)).map_or_else(PadSettings::default, pad_settings);
        self.focus = 0;
        self.page = Page::Home;
        Ok(())
    }

    fn read_has(&self, profile: &Profile) -> Has {
        let look = looks::of(profile, self.account(profile), self.game.as_ref());
        Has::read(&self.home, profile, look)
    }

    fn has(&self, profile: &Profile) -> Option<&Has> {
        self.place_of(&profile.name).and_then(|at| self.has.get(at))
    }

    fn open(&mut self, page: Page) {
        // The same page with something else on it stays where it is.
        if std::mem::discriminant(&page) != std::mem::discriminant(&self.page) {
            self.motion.open();
        }
        self.page = page;
        self.focus = 0;
        self.refused = None;
        self.asking = None;
    }

    fn place_of(&self, name: &str) -> Option<usize> {
        self.profiles.iter().position(|p| p.name == name)
    }

    fn worlds(&self, profile: &Profile) -> &[WorldEntry] {
        self.has(profile).map_or(&[], |has| &has.worlds)
    }

    fn servers(&self, profile: &Profile) -> &[ServerEntry] {
        self.has(profile).map_or(&[], |has| &has.servers)
    }

    /// Back on the profile's home page, the focus where the player left from.
    fn show_home(&mut self, profile: &Profile, from: Go) {
        self.open(Page::Home);
        self.place = self.place_of(&profile.name).unwrap_or(0);
        self.pad = pad_settings(profile);
        let read = self.read_has(profile);
        if let Some(has) = self.has.get_mut(self.place) {
            *has = read;
        }
        self.focus = self.goes().iter().position(|go| *go == from).unwrap_or(0);
    }

    /// The home page for a new profile.
    fn show_new(&mut self, from: Go) {
        self.open(Page::Home);
        self.place = self.profiles.len();
        self.focus = self.goes().iter().position(|go| *go == from).unwrap_or(0);
    }

    /// The home page's buttons, then its tiles.
    fn goes(&self) -> Vec<Go> {
        let Some(profile) = self.profiles.get(self.place) else {
            return vec![Go::New, Go::SignIn];
        };
        let played = !self.worlds(profile).is_empty();
        let mut goes = vec![Go::Play, Go::Skin, Go::Servers];
        if self.missing.is_some() {
            goes[0] = Go::Game;
        } else if played {
            goes = vec![Go::Continue, Go::Play, Go::Skin, Go::Worlds, Go::Servers];
        }
        goes.extend(Kind::ALL.map(Go::Shelf));
        goes.push(Go::Edit);
        goes
    }

    fn show_edit(&mut self, profile: Profile, from: Edit) {
        let place = self.edits(&profile).iter().position(|edit| *edit == from);
        self.open(Page::Edit(profile));
        self.focus = place.unwrap_or(0);
    }

    fn edits(&self, profile: &Profile) -> Vec<Edit> {
        // An account's name is Microsoft's.
        let mut edits = match self.account(profile) {
            Some(_) => vec![Edit::SignOut],
            None => vec![Edit::Rename, Edit::SignIn],
        };
        edits.extend(profiles::removable(&self.home, profile).then_some(Edit::Remove));
        edits
    }

    /// The page's list.
    fn rows(&self) -> Vec<Row> {
        let plain = |key: &str| Row::new(lang::get(key), String::new());
        match &self.page {
            Page::Edit(profile) => (self.edits(profile).into_iter())
                .map(|edit| match edit {
                    Edit::Rename => {
                        Row::new(lang::get("horizon.console.rename"), profile.name.clone())
                    }
                    Edit::SignIn => plain("horizon.console.account.sign_in"),
                    Edit::SignOut => plain("horizon.console.account.sign_out"),
                    Edit::Remove => plain("horizon.console.remove"),
                })
                .collect(),
            Page::Worlds(profile) => (self.worlds(profile).iter())
                .map(|world| Row::new(world.name.clone(), about_world(world)))
                .collect(),
            Page::Servers(profile) => std::iter::once(plain("horizon.console.servers.connect"))
                .chain((self.servers(profile).iter()).map(|s| Row {
                    art: s.icon.clone().map(Art::Encoded),
                    ..Row::new(s.name.clone(), s.ip.clone())
                }))
                .collect(),
            Page::Skins(_, looks) => std::iter::once(plain("horizon.console.skin.find"))
                .chain((looks.iter()).map(|look| Row {
                    art: Some(Art::Skin(look.skin.clone())),
                    ..Row::new(look.name.clone(), String::new())
                }))
                .collect(),
            Page::Shelf(_, _, items) => std::iter::once(plain("horizon.console.get"))
                .chain(items.iter().map(|item| Row {
                    on: Some(item.on),
                    art: Some(item.art.clone()),
                    ..Row::new(item.name.clone(), String::new())
                }))
                .collect(),
            Page::Store(_, _, _, offers) => (offers.iter().flatten())
                .map(|offer| {
                    let detail = if offer.installed {
                        lang::get("horizon.console.installed")
                    } else {
                        short(offer.downloads)
                    };
                    Row {
                        art: offer.art.clone(),
                        ..Row::new(offer.name.clone(), detail)
                    }
                })
                .collect(),
            Page::Home
            | Page::Address(..)
            | Page::Name(..)
            | Page::FindSkin(..)
            | Page::SignIn(..)
            | Page::Starting(_)
            | Page::Find(..)
            | Page::Game(..)
            | Page::Getting(..) => Vec::new(),
            Page::Remove(_) => vec![
                plain("horizon.console.remove.keep"),
                plain("horizon.console.remove"),
            ],
        }
    }

    /// A button pressed. The profile to play, once one is chosen.
    pub fn button(&mut self, button: Button) -> Option<Profile> {
        let before = (self.page.clone(), self.focus, self.place);
        let refused = self.refused.clone();
        let words = self.words().map(str::to_owned);
        let chosen = self.pressed(button);
        let after = (&self.page, self.focus, self.place);
        if self.refused.is_some() && self.refused != refused {
            self.motion.feel(Feel::Refused);
        } else if chosen.is_none() && after == (&before.0, before.1, before.2) {
            // An edge: nothing to feel.
        } else {
            // On the keyboard only a letter changes anything.
            let moved = self.typing() && words.as_deref() == self.words();
            let done = chosen.is_some() || (before.0 != self.page && !moved);
            self.motion
                .feel(if done { Feel::Press } else { Feel::Step });
        }
        chosen
    }

    /// What the last press or answer feels like in the hands, once, and how strong the player wants it.
    pub fn felt(&mut self) -> Option<(Feel, f32)> {
        let feel = self.motion.felt()?;
        let wanted = self.pad.vibration && self.pad.menu_vibration;
        wanted.then_some((feel, self.pad.vibration_strength))
    }

    fn words(&self) -> Option<&str> {
        match &self.page {
            Page::Name(_, words, _)
            | Page::Address(_, words, _)
            | Page::FindSkin(_, words, _)
            | Page::Find(_, _, words, _) => Some(words),
            _ => None,
        }
    }

    fn pressed(&mut self, button: Button) -> Option<Profile> {
        if let Page::Name(_, _, keyboard)
        | Page::Address(_, _, keyboard)
        | Page::FindSkin(_, _, keyboard)
        | Page::Find(_, _, _, keyboard) = &mut self.page
        {
            let output = keyboard.button(button);
            return self.typed(output?);
        }
        let rows = self.rows().len();
        let grid = matches!(self.page, Page::Skins(..));
        match (button, MenuJob::of(button)) {
            // Among the skins every direction is a neighbour, and an edge an edge.
            (Button::DPadUp, _) if grid => {
                self.focus = self.focus.checked_sub(COLUMNS).unwrap_or(self.focus);
            }
            (Button::DPadDown, _) if grid && self.focus / COLUMNS < (rows - 1) / COLUMNS => {
                self.focus = (self.focus + COLUMNS).min(rows - 1);
            }
            (Button::DPadDown, _) if grid => {}
            (Button::DPadLeft, _) if grid => self.focus = self.focus.saturating_sub(1),
            (Button::DPadRight, _) if grid => self.focus = (self.focus + 1).min(rows - 1),
            (Button::DPadUp, _) if rows > 0 => self.focus = (self.focus + rows - 1) % rows,
            (Button::DPadDown, _) if rows > 0 => self.focus = (self.focus + 1) % rows,
            (Button::DPadUp, _) => self.level(false),
            (Button::DPadDown, _) => self.level(true),
            (Button::DPadLeft, _) => self.sideways(false),
            (Button::DPadRight, _) => self.sideways(true),
            (_, Some(MenuJob::PagePrev)) => self.turn(false),
            (_, Some(MenuJob::PageNext)) => self.turn(true),
            // A long list, some at a time.
            (_, Some(MenuJob::GroupPrev)) => self.focus = self.focus.saturating_sub(LEAP),
            (_, Some(MenuJob::GroupNext)) if rows > 0 => {
                self.focus = (self.focus + LEAP).min(rows - 1);
            }
            (_, Some(MenuJob::Confirm)) => return self.confirm(),
            (_, Some(MenuJob::Start)) if self.page == Page::Home => return self.confirm(),
            (_, Some(MenuJob::Alternate)) => self.edit(),
            (_, Some(MenuJob::Back)) => self.back(),
            _ => {}
        }
        None
    }

    /// From the home page's buttons down to its tiles, or up again.
    fn level(&mut self, tiles: bool) {
        let goes = self.goes();
        if self.page == Page::Home
            && let Some(to) = goes.iter().position(|go| go.is_tile() == tiles)
            && goes[self.focus].is_tile() != tiles
        {
            self.focus = to;
        }
    }

    fn sideways(&mut self, right: bool) {
        if self.page != Page::Home {
            self.turn(right);
            return;
        }
        let goes = self.goes();
        let to = if right {
            self.focus + 1
        } else {
            self.focus.wrapping_sub(1)
        };
        // The end of the buttons isn't beside the tiles.
        if (goes.get(to)).is_some_and(|go| go.is_tile() == goes[self.focus].is_tile()) {
            self.focus = to;
        }
    }

    /// The tab before or after: a profile, or a kind of things it has.
    fn turn(&mut self, on: bool) {
        let turned = |at: usize, all: usize| (at + if on { 1 } else { all - 1 }) % all;
        match &self.page {
            Page::Home => self.show_place(turned(self.place, self.profiles.len() + 1)),
            Page::Shelf(_, kind, _) | Page::Store(_, kind, ..) => {
                self.show_kind(Kind::ALL[turned(*kind as usize, Kind::ALL.len())]);
            }
            _ => {}
        }
    }

    fn show_place(&mut self, place: usize) {
        self.motion.open();
        self.pad = self
            .profiles
            .get(place)
            .map_or_else(PadSettings::default, pad_settings);
        self.open(Page::Home);
        self.place = place;
    }

    fn show_kind(&mut self, kind: Kind) {
        match self.page.clone() {
            Page::Shelf(profile, ..) => self.open_shelf(profile, kind, None),
            Page::Store(profile, _, words, _) => self.search(profile, kind, words),
            _ => {}
        }
    }

    /// The page's other button: more of a kind, or other words.
    fn edit(&mut self) {
        match self.page.clone() {
            Page::Store(profile, kind, words, _) => {
                self.open(Page::Find(profile, kind, words, Keyboard::default()));
            }
            Page::Shelf(profile, kind, _) => self.search(profile, kind, String::new()),
            _ => {}
        }
    }

    fn back(&mut self) {
        match self.page.clone() {
            Page::Home => {}
            Page::Game(..) => self.open(Page::Home),
            Page::Edit(profile) => self.show_home(&profile, Go::Edit),
            Page::Starting(profile) => self.home_page(Some(&profile.name)),
            Page::Name(None, ..) => self.show_new(Go::New),
            Page::SignIn(None, _) => self.show_new(Go::SignIn),
            Page::Address(profile, ..) => self.open(Page::Servers(profile)),
            Page::Store(profile, kind, ..) => self.open_shelf(profile, kind, None),
            Page::Find(profile, kind, words, _) => self.search(profile, kind, words),
            Page::Getting(profile, kind, ..) => match self.searched.take() {
                Some((words, offers, focus)) => {
                    self.open(Page::Store(profile, kind, words, Some(offers)));
                    self.focus = focus;
                }
                None => self.open_shelf(profile, kind, None),
            },
            Page::Worlds(profile) => self.show_home(&profile, Go::Worlds),
            Page::Servers(profile) => self.show_home(&profile, Go::Servers),
            Page::Shelf(profile, kind, _) => self.show_home(&profile, Go::Shelf(kind)),
            Page::Skins(profile, _) => self.show_home(&profile, Go::Skin),
            Page::FindSkin(profile, ..) => self.show_skins(profile),
            Page::Remove(profile) => self.show_edit(profile, Edit::Remove),
            Page::Name(Some(profile), ..) => self.show_edit(profile, Edit::Rename),
            Page::SignIn(Some(profile), _) => self.show_edit(profile, Edit::SignIn),
        }
    }

    fn home_page(&mut self, focus: Option<&str>) {
        self.open(Page::Home);
        let shown = self.show_profiles(focus);
        self.attempt(shown);
    }

    /// Whether it was done; else the screen says why.
    fn attempt(&mut self, done: std::io::Result<()>) -> bool {
        self.refused = done.err().map(|e| e.to_string());
        self.refused.is_none()
    }

    fn confirm(&mut self) -> Option<Profile> {
        match self.page.clone() {
            Page::Home => return self.go(),
            Page::Worlds(profile) => {
                let world = self.worlds(&profile).get(self.focus)?.folder.clone();
                return self.start(profile, Some(Goal::World(world)));
            }
            Page::Servers(profile) if self.focus == 0 => {
                self.open(Page::Address(profile, String::new(), Keyboard::default()));
            }
            Page::Servers(profile) => {
                let server = self.servers(&profile).get(self.focus - 1)?.ip.clone();
                return self.start(profile, Some(Goal::Server(server)));
            }
            Page::Edit(profile) => match self.edits(&profile).get(self.focus)? {
                Edit::Rename => {
                    let name = profile.name.clone();
                    self.open(Page::Name(Some(profile), name, Keyboard::default()));
                }
                Edit::SignIn => self.sign_in(Some(profile)),
                Edit::SignOut => {
                    let account = self.account(&profile)?.clone();
                    let signed_out = accounts::sign_out(&self.home, &account);
                    self.accounts = accounts::list(&self.home);
                    self.attempt(signed_out);
                    self.focus = 0;
                }
                Edit::Remove => self.open(Page::Remove(profile)),
            },
            Page::Shelf(profile, kind, _) if self.focus == 0 => {
                self.search(profile, kind, String::new());
            }
            Page::Shelf(profile, kind, items) => {
                let item = items.get(self.focus - 1)?;
                let switched = shelf::switch(&profile, kind, item);
                if self.attempt(switched) {
                    self.open_shelf(profile, kind, Some(&item.id));
                }
            }
            Page::Store(profile, kind, words, offers) => {
                let offers = offers?;
                let offer = offers.get(self.focus)?.clone();
                self.searched = Some((words, offers, self.focus));
                self.get(profile, kind, offer);
            }
            Page::Remove(profile) if self.focus == 1 => {
                let signed_out = match self.account(&profile) {
                    Some(account) => accounts::sign_out(&self.home, account),
                    None => Ok(()),
                };
                let removed = signed_out.and_then(|()| profiles::remove(&self.home, &profile));
                if self.attempt(removed) {
                    self.home_page(None);
                }
            }
            Page::Remove(_) => self.back(),
            Page::Skins(profile, _) if self.focus == 0 => {
                self.open(Page::FindSkin(profile, String::new(), Keyboard::default()));
            }
            Page::Skins(profile, looks) => self.wear(&profile, looks.get(self.focus - 1)?),
            Page::Name(..) | Page::Address(..) | Page::Find(..) | Page::FindSkin(..) => {
                return self.typed(Output::Done);
            }
            Page::Getting(..) | Page::Game(..) => {}
            Page::SignIn(profile, _) if self.refused.is_some() => self.sign_in(profile),
            Page::SignIn(..) | Page::Starting(_) => {}
        }
        None
    }

    /// What the home page's button or tile in focus does.
    fn go(&mut self) -> Option<Profile> {
        let go = *self.goes().get(self.focus)?;
        let profile = match (go, self.profiles.get(self.place)) {
            (Go::New, _) => {
                self.open(Page::Name(None, String::new(), Keyboard::default()));
                return None;
            }
            (Go::SignIn, _) => {
                self.sign_in(None);
                return None;
            }
            (_, profile) => profile?.clone(),
        };
        match go {
            Go::Continue => {
                let world = self.worlds(&profile).first()?.folder.clone();
                return self.start(profile, Some(Goal::World(world)));
            }
            Go::Game => self.get_game(),
            Go::Play => return self.start(profile, None),
            Go::Worlds => self.open(Page::Worlds(profile)),
            Go::Servers => self.open(Page::Servers(profile)),
            Go::Shelf(kind) => self.open_shelf(profile, kind, None),
            Go::Skin => self.show_skins(profile),
            Go::Edit => self.open(Page::Edit(profile)),
            Go::New | Go::SignIn => {}
        }
        None
    }

    fn show_skins(&mut self, profile: Profile) {
        // There for the player to copy skins into.
        let _ = std::fs::create_dir_all(looks::folder(&self.home));
        let looks = looks::all(&self.home, self.game.as_ref());
        // The other arms are another skin: their file is another.
        let worn = self.has(&profile).and_then(|has| has.look.as_ref());
        let worn = worn.and_then(|worn| {
            (looks.iter()).position(|look| look.skin == worn.skin && look.slim == worn.slim)
        });
        self.open(Page::Skins(profile, looks));
        self.focus = worn.map_or(0, |at| at + 1);
    }

    fn wear(&mut self, profile: &Profile, look: &Look) {
        let chosen = looks::choose(profile, look);
        self.show_home(profile, Go::Skin);
        self.attempt(chosen);
    }

    fn find_skin(&mut self, profile: Profile, player: String) {
        self.show_skins(profile);
        self.focus = 0;
        let home = self.home.clone();
        self.asking = Some(Asking::new(move |tell, _| {
            tell(match looks::fetch(&home, &player) {
                Some(look) => Told::Skin(look),
                None => Told::Failed(lang::tr("horizon.console.skin.unknown", &[&player])),
            });
        }));
    }

    /// What the profile has, at `focus`.
    fn open_shelf(&mut self, profile: Profile, kind: Kind, focus: Option<&str>) {
        // There for the player to copy packs into.
        let _ = std::fs::create_dir_all(profiles::packs_folder(&self.home));
        match shelf::items(&self.home, &profile, kind) {
            Ok(items) => {
                let at = focus.and_then(|id| items.iter().position(|item| item.id == id));
                self.open(Page::Shelf(profile, kind, items));
                self.focus = at.map_or(0, |at| at + 1);
            }
            Err(e) => self.refused = Some(e.to_string()),
        }
    }

    fn search(&mut self, profile: Profile, kind: Kind, words: String) {
        let (home, folder, query) = (self.home.clone(), profile.folder.clone(), words.clone());
        self.open(Page::Store(profile, kind, words, None));
        self.asking = Some(Asking::new(move |tell, wanted| {
            let found = shelf::offers(&home, &folder, kind, &query, &|_| wanted());
            tell(found.map_or_else(Told::Failed, Told::Offers));
        }));
    }

    fn get(&mut self, profile: Profile, kind: Kind, offer: Offer) {
        self.open(Page::Getting(profile.clone(), kind, offer.clone(), 0));
        let home = self.home.clone();
        self.asking = Some(Asking::new(move |tell, wanted| {
            let told = std::cell::Cell::new(0);
            let moved = |bytes: u64| {
                // Not every piece: the screen is drawn again for each.
                if bytes / STEP != told.replace(bytes) / STEP {
                    tell(Told::Moved(bytes));
                }
                wanted()
            };
            let got = shelf::get(&home, &profile, kind, &offer, &moved);
            tell(got.map_or_else(Told::Failed, Told::Got));
        }));
    }

    /// What a keyboard, on the screen or a real one, did to the words. The profile to play, once an address
    /// is typed.
    pub fn typed(&mut self, output: Output) -> Option<Profile> {
        if let Page::Find(_, _, words, _)
        | Page::Address(_, words, _)
        | Page::FindSkin(_, words, _) = &mut self.page
        {
            match output {
                Output::Text(text) => {
                    let room = WORDS_MAX.saturating_sub(words.chars().count());
                    words.extend(text.chars().filter(|c| !c.is_control()).take(room));
                }
                Output::Backspace => {
                    words.pop();
                }
                Output::Close if !matches!(self.page, Page::Find(..)) => self.back(),
                Output::Close | Output::Enter | Output::Done => match self.page.clone() {
                    Page::Address(profile, address, _) => {
                        let address = address.trim().to_owned();
                        if !address.is_empty() {
                            return self.start(profile, Some(Goal::Server(address)));
                        }
                    }
                    Page::FindSkin(profile, player, _) => {
                        let player = player.trim().to_owned();
                        if !player.is_empty() {
                            self.find_skin(profile, player);
                        }
                    }
                    _ => self.back(),
                },
                Output::Complete | Output::Previous | Output::Next => {}
            }
            return None;
        }
        self.name_typed(output);
        None
    }

    fn name_typed(&mut self, output: Output) {
        let Page::Name(profile, name, _) = &mut self.page else {
            return;
        };
        match output {
            Output::Text(text) => {
                let allowed = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
                let room = NAME_MAX - name.len();
                name.extend(text.chars().filter(allowed).take(room));
                self.refused = None;
            }
            Output::Backspace => {
                name.pop();
                self.refused = None;
            }
            Output::Close => self.back(),
            Output::Enter | Output::Done => {
                let (profile, name) = (profile.clone(), name.clone());
                let named = match &profile {
                    Some(profile) => profiles::rename(&self.home, profile, &name),
                    // As the first one is set up: a new player starts with its language and controls.
                    None => profiles::create(&self.home, &name, self.profiles.first()),
                };
                if self.attempt(named) {
                    self.home_page(Some(&name));
                }
            }
            Output::Complete | Output::Previous | Output::Next => {}
        }
    }

    /// Whether a real keyboard's keys are a name's letters now.
    pub fn typing(&self) -> bool {
        matches!(
            self.page,
            Page::Name(..) | Page::Address(..) | Page::Find(..) | Page::FindSkin(..)
        )
    }
}

/// A picture in the world's folder.
fn world_art(profile: &Profile, world: &WorldEntry, file: &str) -> Art {
    let saves = profile.folder.join("saves");
    Art::File(saves.join(&world.folder).join(file))
}

/// How the world is played, and when it last was.
fn about_world(world: &WorldEntry) -> String {
    let mode = lang::get(match world.game_mode {
        _ if world.hardcore => "selectWorld.gameMode.hardcore",
        1 => "selectWorld.gameMode.creative",
        2 => "selectWorld.gameMode.adventure",
        3 => "selectWorld.gameMode.spectator",
        _ => "selectWorld.gameMode.survival",
    });
    format!("{mode} · {}", ago(SystemTime::now(), world.modified))
}

/// How long ago `then` was, in one unit.
fn ago(now: SystemTime, then: SystemTime) -> String {
    let minutes = now.duration_since(then).unwrap_or_default().as_secs() / 60;
    let (key, count) = match minutes {
        0..60 => ("horizon.console.ago.minutes", minutes),
        60..1440 => ("horizon.console.ago.hours", minutes / 60),
        _ => ("horizon.console.ago.days", minutes / 1440),
    };
    lang::tr(key, &[&count])
}

/// `24.4K`, `77.1M`.
fn short(count: u64) -> String {
    match count {
        0..1_000 => count.to_string(),
        1_000..1_000_000 => format!("{}.{}K", count / 1_000, count / 100 % 10),
        _ => format!("{}.{}M", count / 1_000_000, count / 100_000 % 10),
    }
}

#[cfg(test)]
mod tests;
