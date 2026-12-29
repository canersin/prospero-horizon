use super::*;
use crate::hud::{HudAtlas, HudBatch};
use std::fs;

struct Home(PathBuf);
impl Home {
    fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("hz-launcher-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("saves/old")).unwrap();
        fs::write(home.join("saves/old/level.dat"), b"").unwrap();
        fs::write(home.join("horizon-player.txt"), "name:Player12345\n").unwrap();
        fs::write(home.join("options.txt"), "lang:tr_tr\n").unwrap();
        Self(home)
    }
    fn names(&self) -> Vec<String> {
        let all = profiles::list(&self.0).unwrap().into_iter();
        all.map(|p| p.name).collect()
    }
}
impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Presses each button; the profile the last one chose.
fn press(launcher: &mut Launcher, buttons: &[Button]) -> Option<Profile> {
    buttons.iter().fold(None, |chosen, button| {
        assert!(chosen.is_none(), "the game has started");
        launcher.button(*button)
    })
}

use Button::{DPadDown as Down, DPadLeft as Left, DPadRight as Right};
use Button::{East, LeftBumper, RightBumper, South, Start, West};

/// To one of the home page's tiles, and into it.
fn visit(launcher: &mut Launcher, go: Go) {
    press(launcher, &[Down]);
    for _ in 0..6 {
        if launcher.goes()[launcher.focus] == go {
            press(launcher, &[South]);
            return;
        }
        press(launcher, &[Right]);
    }
    panic!("no {go:?}");
}

/// A row of the profile's own page.
fn choose(launcher: &mut Launcher, edit: Edit) {
    visit(launcher, Go::Edit);
    let Page::Edit(profile) = &launcher.page else {
        panic!("{:?}", launcher.page);
    };
    let row = launcher.edits(profile).iter().position(|e| *e == edit);
    for _ in 0..row.expect("a row of it") {
        press(launcher, &[Down]);
    }
    press(launcher, &[South]);
}

/// A world the game can open.
fn world(folder: &std::path::Path, name: &str, played: i64) {
    use horizon_core::nbt::Tag;
    let folder = folder.join("saves").join(name);
    fs::create_dir_all(&folder).unwrap();
    let settings = crate::save::new_world_gen_settings(1, Default::default(), None, None);
    let data = Tag::compound([
        ("LevelName", Tag::String(name.into())),
        ("version", Tag::Int(19133)),
        ("DataVersion", Tag::Int(horizon_world::WORLD_DATA_VERSION)),
        ("LastPlayed", Tag::Long(played)),
        ("WorldGenSettings", settings),
    ]);
    crate::save::write_dat(&folder.join("level.dat"), Tag::compound([("Data", data)])).unwrap();
}

#[test]
fn a_controller_makes_a_profile_and_plays_it() {
    let home = Home::new("new");
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    // The new one is after the first; `q`, `w`, `e` on the keyboard, then its Done.
    assert!(
        press(
            &mut launcher,
            &[RightBumper, South, South, Right, South, Right, South, Start]
        )
        .is_none()
    );
    assert_eq!(home.names(), ["Player12345", "qwe"]);
    let played = press(&mut launcher, &[South]).unwrap();
    assert_eq!((played.name.as_str(), played.worlds), ("qwe", 0));
    // The next start begins at it; the first one has the old worlds.
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    let first = press(&mut launcher, &[LeftBumper, South]).unwrap();
    assert_eq!(
        (first.name.as_str(), first.worlds, first.folder),
        ("Player12345", 1, home.0.clone())
    );
}

#[test]
fn a_controller_renames_and_removes() {
    let home = Home::new("edit");
    profiles::create(&home.0, "Ece", None).unwrap();
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    // The first one's name, from its edit page. A name nobody can have is refused, and says so.
    choose(&mut launcher, Edit::Rename);
    (0..NAME_MAX).for_each(|_| assert!(launcher.typed(Output::Backspace).is_none()));
    launcher.typed(Output::Done);
    assert!(launcher.refused.is_some());
    launcher.typed(Output::Text("Can Öz!_".into()));
    launcher.typed(Output::Done);
    assert_eq!(home.names(), ["Canz_", "Ece"]);
    // It can't be removed.
    assert!(
        !launcher
            .edits(&launcher.profiles[0])
            .contains(&Edit::Remove)
    );
    // The other one can, after a question that begins at Keep.
    press(&mut launcher, &[RightBumper]);
    choose(&mut launcher, Edit::Remove);
    press(&mut launcher, &[South]);
    assert_eq!(home.names(), ["Canz_", "Ece"]);
    // Back where the question came from.
    press(&mut launcher, &[South, Down, South]);
    assert_eq!(home.names(), ["Canz_"]);
}

#[test]
fn the_pointer_plays_only_with_the_play_button() {
    let home = Home::new("click");
    profiles::create(&home.0, "Ece", None).unwrap();
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    let atlas = HudAtlas::boot();
    let click = |launcher: &mut Launcher, spot: Spot| {
        let mut batch = HudBatch::scratch([1920, 1080]);
        let mut ui = Ui::new(&atlas, &mut batch, (0.0, 0.0));
        launcher.draw(&mut ui);
        let at = launcher.spots.iter().find(|(_, s)| *s == spot);
        let ([x, y, w, h], _) = *at.expect("on the screen");
        assert!(x >= 0.0 && x + w <= ui.w && y >= 0.0 && y + h <= ui.h);
        ui.cursor = (x + w / 2.0, y + h / 2.0);
        launcher.click(&ui)
    };
    assert!(click(&mut launcher, Spot::Place(1)).is_none());
    // Its packs, another kind by its tab, and back by the button's picture.
    let shelf = launcher
        .goes()
        .iter()
        .position(|go| *go == Go::Shelf(Kind::Packs));
    assert!(click(&mut launcher, Spot::Go(shelf.unwrap())).is_none());
    assert!(matches!(launcher.page, Page::Shelf(_, Kind::Packs, _)));
    click(&mut launcher, Spot::Tab(Kind::Shaders));
    assert!(matches!(launcher.page, Page::Shelf(_, Kind::Shaders, _)));
    click(&mut launcher, Spot::Press(East));
    assert_eq!(click(&mut launcher, Spot::Go(0)).unwrap().name, "Ece");
}

#[test]
fn a_profile_starts_in_a_world_or_on_a_server() {
    let home = Home::new("worlds");
    world(&home.0, "Old", 1_000);
    world(&home.0, "New", 2_000);
    let server = ServerEntry::new("Friends", "mc.example.org:25570");
    servers::save(&home.0.join("servers.dat"), &[server]).unwrap();
    let start = |buttons: &[Button]| {
        let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
        let played = press(&mut launcher, buttons);
        assert_eq!(played.expect("it starts").name, "Player12345");
        launcher.goal().cloned()
    };
    let world = |name: &str| Some(Goal::World(name.into()));
    let server = |address: &str| Some(Goal::Server(address.into()));
    // The last world is one press away, the title screen beside it. The one that can't be read, "old" of
    // `Home`, is left to the game.
    assert_eq!(start(&[South]), world("New"));
    assert_eq!(start(&[Right, South]), None);
    assert_eq!(start(&[Right, Left, South]), world("New"));
    assert_eq!(start(&[Down, South, Down, South]), world("Old"));
    let servers = [Down, Right, South];
    assert_eq!(
        start(&[&servers[..], &[Down, South]].concat()),
        server("mc.example.org:25570")
    );
    // Any other by its address: `q`, then Done.
    assert_eq!(
        start(&[&servers[..], &[South, South, Start]].concat()),
        server("q")
    );
}

/// Microsoft's, Xbox Live's and Minecraft's answers, from one server: the player types the code at the second
/// question. Its requests' first lines.
fn services(name: &'static str, lasts: u64) -> (Services, std::sync::mpsc::Receiver<String>) {
    use std::io::{BufRead, BufReader, Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let (tell, asked) = channel();
    std::thread::spawn(move || {
        let mut typed = false;
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let (mut first, mut length, mut bearer) = (String::new(), 0, String::new());
            stream.read_line(&mut first).unwrap();
            loop {
                let mut line = String::new();
                stream.read_line(&mut line).unwrap();
                let lower = line.trim().to_lowercase();
                if lower.is_empty() {
                    break;
                }
                if let Some(n) = lower.strip_prefix("content-length: ") {
                    length = n.parse().unwrap();
                }
                bearer += lower.strip_prefix("authorization: ").unwrap_or_default();
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let body = String::from_utf8(body).unwrap();
            let path = first.split(' ').nth(1).unwrap().to_owned();
            let (status, answer) = match path.as_str() {
                "/ms/devicecode" => (200, r#"{"user_code":"ABCD1234","device_code":"dev","verification_uri":"https://www.microsoft.com/link","interval":1,"expires_in":60}"#.to_owned()),
                "/ms/token" if body.contains("device_code=dev") && !typed => {
                    typed = true;
                    (400, r#"{"error":"authorization_pending"}"#.to_owned())
                }
                "/ms/token" if body.contains("refresh_token=gone") => (400, r#"{"error":"invalid_grant"}"#.to_owned()),
                "/ms/token" => (200, r#"{"access_token":"ms","refresh_token":"new"}"#.to_owned()),
                "/xbox" => { assert!(body.contains("d=ms")); (200, r#"{"Token":"user"}"#.to_owned()) }
                "/xsts" => (200, r#"{"Token":"xsts","DisplayClaims":{"xui":[{"uhs":"hash","xid":"25"}]}}"#.to_owned()),
                "/mc/launcher/login" => { assert!(body.contains("XBL3.0 x=hash;xsts")); (200, format!(r#"{{"access_token":"game","expires_in":{lasts}}}"#)) }
                "/mc/entitlements/mcstore" => { assert_eq!(bearer, "bearer game"); (200, r#"{"items":[{"name":"game_minecraft"}]}"#.to_owned()) }
                "/mc/minecraft/profile" => (200, format!(r#"{{"id":"00000000000000000000000000000abc","name":"{name}"}}"#)),
                _ => (404, String::new()),
            };
            write!(
                stream.get_mut(),
                "HTTP/1.1 {status} .\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{answer}",
                answer.len()
            )
            .unwrap();
            let _ = tell.send(path);
        }
    });
    let services = Services {
        microsoft: format!("{at}/ms"),
        xbox: format!("{at}/xbox"),
        xsts: format!("{at}/xsts"),
        minecraft: format!("{at}/mc"),
    };
    (services, asked)
}

/// Ticks until what was asked has ended; the profile to play, if any.
fn settle(launcher: &mut Launcher) -> Option<Profile> {
    let since = std::time::Instant::now();
    while launcher.asking.is_some() {
        assert!(since.elapsed().as_secs() < 20, "no end to it");
        let (_, chosen) = launcher.tick();
        if chosen.is_some() {
            return chosen;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    None
}

const ID: &str = "00000000-1111-2222-3333-444444444444";

#[test]
fn an_account_takes_over_a_profile_and_plays() {
    let home = Home::new("account");
    let (services, asked) = services("CanMC", 86_400);
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    launcher.services = services;
    // Without an app of its own it says where its id goes, and asks nobody.
    choose(&mut launcher, Edit::SignIn);
    assert!(settle(&mut launcher).is_none());
    let file = home.0.join("microsoft-client-id.txt");
    let told = lang::tr(Refusal::NoClientId.key(), &[&file.display()]);
    assert_eq!(launcher.refused, Some(told));
    fs::write(file, format!("{ID}\r\n")).unwrap();
    // The page stays, and tries again.
    press(&mut launcher, &[South]);
    assert!(settle(&mut launcher).is_none());
    assert_eq!(launcher.refused, None);
    // The first profile has the account's name now, and still its world.
    assert_eq!(home.names(), ["CanMC"]);
    assert_eq!(
        crate::offline_name::former(&home.0).as_deref(),
        Some("Player12345")
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file = home
            .0
            .join("accounts/00000000000000000000000000000abc.json");
        assert_eq!(
            fs::metadata(file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    // Its token is new: playing asks nobody.
    let before = asked.try_iter().count();
    assert!(before > 0);
    assert!(press(&mut launcher, &[South]).is_none());
    let played = settle(&mut launcher).unwrap();
    assert_eq!((played.name.as_str(), played.worlds), ("CanMC", 1));
    assert_eq!(asked.try_iter().count(), 0);
    // Signed out it is an offline profile again.
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    choose(&mut launcher, Edit::SignOut);
    assert!(accounts::list(&home.0).is_empty());
    assert_eq!(home.names(), ["CanMC"]);
}

#[test]
fn without_the_game_an_owner_gets_it_before_playing() {
    let home = Home::new("missing");
    fs::write(home.0.join("microsoft-client-id.txt"), ID).unwrap();
    let missing = || Missing::at(&home.0.join("resources"), &home.0.join("no-tables.zip"));
    let open = || {
        let launcher = Launcher::new(home.0.clone(), None).unwrap();
        launcher.without_game(missing())
    };
    let mut launcher = open();
    launcher.services = services("CanMC", 86_400).0;
    // Whoever hasn't signed in signs in first, and goes on to the download by themselves.
    assert!(press(&mut launcher, &[South]).is_none());
    assert!(matches!(launcher.page, Page::SignIn(Some(_), _)));
    assert!(settle(&mut launcher).is_none());
    assert_eq!(home.names(), ["CanMC"]);
    // This title came without its tables: it says so, and nothing starts.
    assert_eq!(launcher.page, Page::Home);
    assert!(launcher.refused.is_some());
    // A server is no way around it.
    visit(&mut launcher, Go::Servers);
    press(&mut launcher, &[South]);
    launcher.typed(Output::Text("example.org".into()));
    assert!(launcher.typed(Output::Done).is_none());
    assert!(settle(&mut launcher).is_none());
    // With the files there it plays.
    fs::create_dir_all(home.0.join("resources")).unwrap();
    fs::write(home.0.join("resources/horizon-resources.json"), "{}").unwrap();
    let mut launcher = open();
    press(&mut launcher, &[South]);
    assert_eq!(settle(&mut launcher).unwrap().name, "CanMC");
}

#[test]
fn an_old_token_is_renewed_or_the_player_told() {
    let home = Home::new("renew");
    fs::write(home.0.join("microsoft-client-id.txt"), ID).unwrap();
    let account = |refresh: &str| Account {
        name: "Player12345".into(),
        uuid: format!("{:032x}", 0xabc),
        xuid: None,
        refresh_token: refresh.into(),
        minecraft_token: "old".into(),
        expires_at: 0,
    };
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    // The account has another name since.
    accounts::save(&home.0, &account("good")).unwrap();
    launcher.services = services("NewName", 86_400).0;
    launcher.show_profiles(None).unwrap();
    press(&mut launcher, &[South]);
    assert_eq!(settle(&mut launcher).unwrap().name, "NewName");
    let kept = accounts::of(&home.0, "NewName").unwrap();
    assert_eq!(
        (kept.refresh_token.as_str(), kept.minecraft_token.as_str()),
        ("new", "game")
    );
    // Microsoft refuses: the player is told, and doesn't start as someone else.
    let gone = Account {
        name: "NewName".into(),
        ..account("gone")
    };
    accounts::save(&home.0, &gone).unwrap();
    launcher.home_page(None);
    press(&mut launcher, &[South]);
    assert!(settle(&mut launcher).is_none());
    assert_eq!(
        launcher.refused,
        Some(lang::get(Refusal::SignInAgain.key()))
    );
    // Nobody answers: the player's worlds need no service.
    let nobody = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    launcher.services.microsoft = format!("http://{nobody}");
    press(&mut launcher, &[South]);
    assert_eq!(settle(&mut launcher).unwrap().name, "NewName");
}

#[test]
fn a_store_that_cant_be_reached_says_so_and_leads_back() {
    let home = Home::new("store");
    let mut launcher = Launcher::new(home.0.clone(), None).unwrap();
    // Mods, then more of them: no registry is plugged in here.
    visit(&mut launcher, Go::Shelf(Kind::Packs));
    // The shoulder buttons go from one kind to the next.
    press(&mut launcher, &[RightBumper, RightBumper, South]);
    assert!(settle(&mut launcher).is_none());
    assert!(launcher.refused.is_some());
    // Its search has a keyboard, whose words are asked for.
    press(&mut launcher, &[West, South, Start]);
    assert!(
        matches!(&launcher.page, Page::Store(_, Kind::Mods, words, _) if words == "q"),
        "{:?}",
        launcher.about()
    );
    settle(&mut launcher);
    press(&mut launcher, &[East]);
    assert!(matches!(launcher.page, Page::Shelf(_, Kind::Mods, _)));
    // And from there to the tile it came from.
    press(&mut launcher, &[East]);
    assert_eq!(launcher.goes()[launcher.focus], Go::Shelf(Kind::Mods));
}

/// A skin of one colour, its arms slim or not.
fn skin(red: u8, slim: bool) -> Vec<u8> {
    let mut rgba = [red, 90, 90, 255].repeat(64 * 64);
    if slim {
        // The column beside the right arm's three.
        (20..32).for_each(|y| rgba[(y * 64 + 54) * 4 + 3] = 0);
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 64, 64);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&rgba).unwrap();
    writer.finish().unwrap();
    out
}

#[test]
fn a_chosen_skin_is_the_profiles_and_stays() {
    let home = Home::new("skin");
    let players = home
        .0
        .join("game/assets/minecraft/textures/entity/player/wide");
    fs::create_dir_all(&players).unwrap();
    fs::write(players.join("steve.png"), skin(1, false)).unwrap();
    fs::create_dir_all(home.0.join("skins")).unwrap();
    fs::write(home.0.join("skins/Mine.png"), skin(2, true)).unwrap();
    fs::write(home.0.join("skins/broken.png"), b"no picture").unwrap();
    let game = || Some(ResourceSource::directory(home.0.join("game")));
    let mut launcher = Launcher::new(home.0.clone(), game()).unwrap();
    // After the way to a player's: the player's own that can be read, then the game's.
    press(&mut launcher, &[Right, South]);
    let names: Vec<_> = launcher.rows().into_iter().map(|row| row.label).collect();
    assert_eq!(names[1..], ["Mine", "Steve"]);
    let worn = |launcher: &Launcher| {
        let look = launcher.has[0].look.clone().unwrap();
        (look.skin.to_vec(), look.slim)
    };
    launcher.focus = 1;
    press(&mut launcher, &[South]);
    assert_eq!(launcher.goes()[launcher.focus], Go::Skin);
    assert_eq!(worn(&launcher), (skin(2, true), true));
    // Another one with other arms takes its place, also after a new start; the choice begins at it.
    press(&mut launcher, &[South, Right, South]);
    let mut launcher = Launcher::new(home.0.clone(), game()).unwrap();
    assert_eq!(worn(&launcher), (skin(1, false), false));
    press(&mut launcher, &[Right, South]);
    assert_eq!(launcher.focus, 2);
}
