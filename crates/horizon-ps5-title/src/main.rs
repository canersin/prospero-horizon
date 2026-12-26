//! Prospero Horizon's executable (docs/ps5.md): the game, with Horizon's mod registry for the title's launcher.
#![forbid(unsafe_code)]

mod registry;

static GAME_IDENTITY: [u8; horizon_game::GAME_IDENTITY.len()] = horizon_game::GAME_IDENTITY;

fn main() {
    horizon_game::run_main(|| {
        std::hint::black_box(&GAME_IDENTITY);
        if horizon_platform::hooks::register(&registry::Registry).is_err() {
            eprintln!("Registry: too late to plug in");
        }
        horizon_game::main();
    });
}
