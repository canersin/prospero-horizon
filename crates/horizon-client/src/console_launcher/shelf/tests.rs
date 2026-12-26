use super::*;

#[test]
fn what_a_profile_has_is_switched_where_the_game_reads_it() {
    let home = std::env::temp_dir().join(format!("hz-shelf-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    for name in ["bsl.zip", "other.zip"] {
        fs::create_dir_all(home.join("shaderpacks")).unwrap();
        fs::write(home.join("shaderpacks").join(name), b"").unwrap();
    }
    fs::create_dir_all(home.join("horizon-mods")).unwrap();
    let manifest = "id = \"ruby\"\nname = \"Ruby\"\nversion = \"1.0\"\napi = \"0.2\"\nside = \"both\"\ncapabilities = [\"registries\"]\n";
    let ruby = horizon_mod_package::Package::write_files(manifest, &[]).unwrap();
    fs::write(home.join("horizon-mods/ruby.hmod"), ruby).unwrap();
    fs::write(home.join("horizon-player.txt"), "name:Ece\n").unwrap();
    fs::write(home.join("horizon-graphics.txt"), "lodDistance:8\n").unwrap();
    let profile = profiles::list(&home).unwrap().remove(0);
    let on = |kind| -> Vec<String> {
        let items = items(&home, &profile, kind).unwrap().into_iter();
        items.filter(|item| item.on).map(|item| item.name).collect()
    };
    let flip = |kind, name: &str| {
        let items = items(&home, &profile, kind).unwrap();
        let item = items.iter().find(|item| item.name == name).unwrap();
        switch(&profile, kind, item).unwrap();
    };

    // One shader pack at a time, and the player's other graphics settings stay.
    assert!(on(Kind::Shaders).is_empty());
    flip(Kind::Shaders, "bsl");
    flip(Kind::Shaders, "other");
    assert_eq!(on(Kind::Shaders), ["other"]);
    let game = crate::graphics::Graphics::load(&home);
    assert_eq!(
        (game.shader_pack.as_str(), game.lod_distance),
        ("other.zip", 8)
    );
    flip(Kind::Shaders, "other");
    assert!(on(Kind::Shaders).is_empty());

    flip(Kind::Mods, "Ruby");
    assert_eq!(on(Kind::Mods), ["Ruby"]);
    assert!(ModList::load(&home).enabled.contains("ruby"));
    flip(Kind::Mods, "Ruby");
    assert!(on(Kind::Mods).is_empty());
    fs::remove_dir_all(&home).unwrap();
}
