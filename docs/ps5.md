# PlayStation 5

Prospero Horizon is Horizon as a native PS5 title, for consoles that already run homebrew. The game's
code is unchanged; only the layers under it know the console.

**Status: playable, tested on one console** (system software 14.23). Worlds can be made, played and saved at 3840x2160 through
RADV, with sound, multiplayer on online-mode servers, a DualSense or an Xbox controller on a cable, a keyboard, a mouse, resource packs and shader packs. The log names
what the console refuses or lacks. Players' instructions are in the [README](../README.md); this page is for who builds it.

## Build it

Needs Linux, the toolchain's sources (`rustup component add rust-src`), Clang, and two projects built
beside this one, both GPL-3.0:

- [PS5_PayloadSDK](https://github.com/mihawk-99/PS5_PayloadSDK), installed with its
  `platform/tools/setup-sdk.sh`. Revision `88d6e41ec7ee` is the one tried. Older ones lack libc functions
  the game needs: `getcwd` faults on the console without the SDK's own.
- [PS5_Vulkan](https://github.com/mihawk-99/PS5_Vulkan) (`7f492b44`): run `tools/setup-native-dependencies.sh`,
  `tools/build-radv.sh release` and `tools/rebuild-libc.sh`. For VSync off, build RADV with this repository's
  [`tools/ps5/radv-mailbox.patch`](../tools/ps5/radv-mailbox.patch): commit it on PS5_Mesa's pinned revision and pass
  the new one as `PS5_MESA_REVISION`. Without it the driver only presents at the display's refreshes, and the setting does nothing.

```sh
export PS5_VULKAN=/path/to/PS5_Vulkan PS5_PAYLOAD_SDK=/path/to/ps5-sdk
python3 tools/ps5/cargo.py build --profile fast -p horizon-ps5-title --features system-allocator
python3 tools/ps5/package.py
```

`horizon-ps5-title` is the game without cpal and gilrs, which have no PS5 backend, and with Horizon's mod registry plugged
in for the launcher. `system-allocator` drops
mimalloc: a title's memory comes from the console's direct memory, which the platform layer's `malloc`
hands out. The result is `dist/PPSA99364/` and its zip.

## Start it

1. Install the `PPSA99364` folder with a homebrew loader that gives titles access to `/data`.
2. Start it, press *Download the game* and sign in ([Game files](#game-files)). Or prepare the resources on a PC from your own
   copy of the game ([native client](native-client.md)), and copy the prepared folder to `/data/horizon/resources`, so that
   `/data/horizon/resources/horizon-resources.json` exists (`/data/homebrew/horizon/resources` and
   `resources` in the title's folder work too). `python3 tools/ps5/package.py fast /path/to/resources` puts them
   in the title: one folder to copy, for your own console only, as the files are Mojang's.
   `assets/minecraft/sounds` is half of the size: without it the title is silent.
3. Worlds, settings and `logs/latest.log` are in `/data/horizon`. When the game stops, a notification shows
   the end of its error output, which is also in `/data/horizon/title.log`
   (`title.log.old`: the start before). A crash shows a notification with its address in the
   image, for `llvm-addr2line -e target/x86_64-ps5-freebsd/fast/prospero-horizon`.

## How it fits together

| Layer | Where | What it does |
|---|---|---|
| Target | `tools/ps5/x86_64-ps5-freebsd.json` | FreeBSD on Zen 2 with `target_vendor = "ps5"`, which is what code tests for. Thread locals go through pthread keys, and a panic aborts. |
| `std` | `tools/ps5/cargo.py`, `.cargo/config.toml` | Builds `std` for the console's FreeBSD 11 structures from a patched copy; the installed toolchain is not touched. |
| Link | `tools/ps5/link.py`, `tools/ps5/cc.py` | Links the title with RADV and the SDK, only against modules the console gives a title: any other import would be null there. The keyboard, mouse and USB modules are loaded when the title runs (`title/modules.c`). |
| Start and libc | `tools/ps5/title` | The little C that runs before or under Rust: log, crash report, arguments, and libc functions the console lacks. |
| Package | `tools/ps5/package.py` | Converts and signs `eboot.bin`, and adds the title's metadata. |
| Window | `third_party/winit/src/platform_impl/ps5` | One 3840x2160 window that is always in front, the event loop, and keyboards and mice through `libSceKeyboard` and `libSceMouse`. Keys type as on a Turkish Q keyboard when the console is in Turkish, else as on a US one. The console draws no pointer: `pointer_ps5.rs` in `crates/horizon-client/src/game/interface` does. |
| Controller | `crates/horizon-ps5-pad`, `hardware_ps5.rs` in `crates/horizon-client/src/game/interface/pad` | The DualSense of the user who started the title, through `libScePad`: buttons, sticks, vibration and light bar. The console keeps the Create button, so the touch pad's click is Select. An Xbox controller works on a USB cable only, through `libSceUsbd`: any maker's, known by its interfaces. Only devices of the vendor-specific class are opened: opening a keyboard takes it from the console. `libSceKeyboard` reports nothing for some USB keyboards; after 3 s without one, `usb_keyboard.rs` takes the keyboard and reads its boot reports, one packet a read: a full packet doesn't end a longer one. |
| Surface | `third_party/wgpu-hal/src/vulkan/ps5.rs` | Calls the RADV linked into the title and presents on the display through `VK_KHR_display`. |

## Frame rate

The title asks for 120 Hz, which the console grants when the display takes it at the output resolution; otherwise it is
60 Hz. With VSync off the game draws as fast as it can and each refresh shows the newest finished frame, so the picture
doesn't tear. Frame Generation (FSR 3.1) with VSync on draws at half the refresh rate and makes the other half.

The render and server threads run ahead of the workers (`scePthreadSetprio` in `crates/horizon-threads`), so a chunk load doesn't
hold a frame back. In a world `title.log` gets a `frames:` line every 10 s: the rate, the longest frame, and the step that took
most of it.

## Profiles

The title starts with a launcher of its own (`crates/horizon-client/src/console_launcher`), because nothing else on the console
chooses who plays. It works with a controller alone. L1 and R1 go from one profile to the next, and the last tab makes a new one.
A profile's page opens on *Continue*, its last world, with the game's main menu beside it, then the player's skin. Tiles below lead to
its worlds, servers, resource packs, shader packs and mods, and to its name and account. A profile is a player name and a game folder,
so all of these are its own.

Worlds, servers, packs, mods and skins show their own pictures, read on threads (`gallery.rs`); the game's own textures stand in for
what has none. A world's is `horizon-view.png` in its folder, a frame the game keeps each time the world is played, else its `icon.png`.

- The first profile is `/data/horizon` itself: what was there before the launcher is still where it was.
- The others are `/data/horizon/splitscreen/profiles/<name>`, the profiles splitscreen's players pick from. A new one starts with
  the first one's settings.
- Removing one only hides it. A new profile with the same name brings its worlds back.
- Packs go to `/data/horizon/resourcepacks`. Turning one on in another profile copies it there.
- A world or server chosen here opens without the title screen, as `--quickPlaySingleplayer` and `--quickPlayMultiplayer`. Worlds that
  would ask something first (a backup, an experimental warning, recovery) are only in the game's own list.
- A server can be one saved in the game or a typed address. Without a Microsoft account only servers in offline mode let a player in.
- A skin (`looks.rs`) is one of the game's, one the player copied to `/data/horizon/skins` as a `.png`, or the one a player wears now,
  found by their name. It is kept in the profile's folder and is only what this console shows where neither the server nor a
  Microsoft account gives one: others online don't see it.
- A new name moves the player's things in each world as it next opens, as signing in to an account does.

The choice becomes the game's `--game-dir` and `--name` (`game/runtime/launcher_ps5.rs`). The launcher's window, graphics device and
event loop are gone before the game makes its own. While it is open, `ahead.rs` reads the files of a start, so that one after the
console was off need not wait for the disk; `title.log` says how long that took. If it can't open, `title.log` says why and the first profile starts.

## Artwork

The landscape behind the title on the home screen and behind the launcher is this port's own: `tools/ps5/art/scene.cpp` makes its
blocks, colours and light, with nothing of Minecraft's in it. `package.py` draws it at 3840x2160 the first time, and `dds.cpp` writes it as
the console wants it, `sce_sys/pic0.dds` and `pic1.dds`: one level of BC7. After a change to the scene, make the two copies in the
repository again: `crates/horizon-client/assets/horizon/console/background.jpg` (1920x1080) and `title/icon0.png` (512x512,
`scene 1024 1024 160 icon.ppm icon`, halved).

The home screen shows a still picture. In the launcher (`console_launcher/view.rs`) it wanders slowly, petals cross it, and what comes
into focus grows for a moment, so the launcher draws 60 pictures a second while it is open.

## Packs and mods

Three tiles list a profile's resource packs, shader packs and mods, one tab each, turn them on and off, and get more: the most downloaded
ones, or what a search finds. What was got is on at once, in that profile only. The code is `console_launcher/shelf.rs`.

- **Resource packs** are Modrinth's, the file for this game's version, checked against the SHA-1 Modrinth lists.
- **Shader packs and mods** are Horizon's registry's. `crates/horizon-ps5-title/src/registry.rs` verifies its signed list as
  Horizon's launcher does, and `mod_registry.rs` checks each file against it. The list's records are in `/data/horizon/registry`.
- **Native mods are not offered**: Horizon's launcher compiles them into a game. Java mods don't run in Horizon.
- **WebAssembly mods are interpreted**, as a title may make no memory executable: `INTERPRETED` in `crates/horizon-mod-wasm` selects
  Wasmtime's Pulley, with no signals and no protected memory. The first start with a mod translates it, and keeps the result in
  `.horizon-cache/wasm`. They run slower than elsewhere, so a call of theirs may take 1 s of wall time instead of 100 ms of processor time.
  They need `horizon-wasm-std.wasm` beside `eboot.bin`: put it in `dist/` before packaging.
- Nothing here deletes a file: turned off, it stays in the profile's folder.

No shader pack has been measured at 4K. A failed download's reason is in `title.log`.

The mods' files are mirrored over the game's prepared ones with symbolic links, which a title can't make. `tools/ps5/title/links.c`
keeps each link as a small file, `NAME.ps5-link`, under `.horizon-cache/mod-content`, and the title's file calls follow it.

## Game files

The title has none of Minecraft's files. Without prepared ones (`horizon-resources.json` in `/data/horizon/resources`,
`/data/homebrew/horizon/resources` or the title's own `resources`) the launcher has *Download the game* in place of *Play*. It
needs a signed-in account, which signing in found to own the game. `console_launcher/game_files.rs` then downloads the version
`research-lock.json` pins from Mojang, checks every file against its SHA-1, and prepares it on the console as in
[prepare-without-java.md](prepare-without-java.md), with the computed tables the title brings in `/app0/horizon-facts.zip`.

- The console makes some ten files a second, and the game has 29,000. So a download is a few large files in
  `/data/horizon/resources.part`, which stay until all is prepared: a stopped one goes on where it was.
- What is prepared is about 60 files. The small ones are in two: `horizon-data.bin`, which the game reads by itself
  (`prepared_files.rs`), and `horizon-sounds.bin` of the same layout. `title/pack.c` shows both as the folders they stand for,
  so mods and packs find each file under its name. A folder prepared on a PC and copied works as before.
- They are prepared in `resources.ready` and get their name last. A folder that was there without its last file, such as an
  unfinished copy, becomes `resources.unfinished-<time>`: nothing of the player's is deleted.
- `package.py` takes the tables from `dist/horizon-facts.zip`. Make them once per version, from files prepared on a PC with Java:

```sh
cargo run --release -p horizon-prepare -- pack-facts --resources .local/horizon-client/26.4.1 --out dist/horizon-facts.zip
```

## Accounts

A profile can be a Microsoft account that owns Minecraft: Java Edition: *Sign in with Microsoft* on the last tab makes one
of the account's name, and on a profile's own page gives the account to that profile, whose name and things in its worlds
become the account's. The launcher shows a code to type on a phone, and a QR code that opens the page. Splitscreen's players can be the other
accounts. An account is what servers in online mode ask for; everything else works without one.

- **This port has a Microsoft app of its own**, whose client ID, no secret, `tools/ps5/cargo.py` builds in. Horizon's is not for
  forks and ports ([forking.md](forking.md#microsoft-sign-in-in-a-fork)), and neither is this one's: another port registers its own
  as in [microsoft-account.md](microsoft-account.md), and builds with it in `HORIZON_MSA_CLIENT_ID`. An ID in
  `/data/horizon/microsoft-client-id.txt` wins over the built-in one. Mojang has put this port's app on
  the list its services let in; an app that isn't on it is refused at the last step, and the launcher says so.
- **The tokens are plain files**, `/data/horizon/accounts/<uuid>.json`: a title has no keychain. Whoever can read the console's
  `/data`, over FTP or a file manager say, can use the account until its owner signs it out at microsoft.com. *Sign out of
  Microsoft* deletes the file.
- A token is renewed before the game starts. Without an answer from the services the profile still plays its own worlds.

The code is `console_launcher/microsoft.rs` (the requests), `accounts.rs` (the files) and `qr.rs`.

## Names on the network

The console refuses `getaddrinfo` to a title. `tools/ps5/title/net.c` stands in for it, and
`crates/horizon-protocol/src/resolver/ps5.rs` asks for the IPv4 addresses, and for a server's `_minecraft._tcp` record: first of the
name servers in the console's network settings (`sceNetCtlGetInfo`), then, when none of them answers, of 1.1.1.1 and 8.8.8.8.
`title.log` says how many servers the console named.

It refuses every `ioctl` on a socket too, which is how Rust's `connect_timeout` makes one that doesn't wait: `net.c` does that with
the console's own socket option, `SO_NBIO`. A connection the console itself refuses is in `title.log`.

Nor does it copy a socket's descriptor, which a connection does to read and write at the same time: in `libc.c` the copy is the
same descriptor, closed with the last of them.

## Splitscreen

A player needs a controller of its own, so a console user of its own: turn the second controller on and sign in another
user. Splitscreen is on from the start here: enter a world, press a button on the second controller, then its confirm
button to join, and pick or create a profile, the launcher's own among them. Up to four DualSenses, or one Xbox controller on a cable among them.

## Sound

The game's own mixer plays through `libSceAudioOut`, 48 kHz stereo, on the title's main port
(`crates/horizon-ps5-audio`; `audio/console.rs` in `crates/horizon-client-render` puts it where cpal is elsewhere). The system decides where that is heard, so a
controller's headphones, a headset and the television need nothing here. If the console gives no output, `title.log` says why and the game
is silent.

## What is missing

1. **More of the controllers.** Adaptive triggers, Xbox controllers without a cable, and USB controllers that aren't Xbox ones.
2. **Native mods.** They would have to be built into the title.

Two limits differ from other platforms. The guest stack is 16 MiB instead of 128, which also lowers how deep functions can call each other. The display is always 4K.

The package has none of the game's code, art or sounds: the console downloads them from Mojang for an account that owns the game.
`horizon-facts.zip` in it holds the tables computed from the game.

## References

[Ruffle Flash PS5](https://github.com/ZiZc3/Ruffle-Flash-PS5) showed that Rust and wgpu work on the
console, and [ProsperoCraft](https://github.com/mateo-cogeanu/ProsperoCraft) runs Minecraft's Java client
there. Both are GPL-3.0, as are PS5_Vulkan and the payload SDK: no code of theirs is in this repository,
and a title linked with the last two is distributed under the GPL.
