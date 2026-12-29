# Prospero Horizon

**English** · [Türkçe](README.tr.md)

An unofficial, non-commercial port of [Horizon](https://github.com/horizon-rust/horizon), the open-source Minecraft: Java Edition
26.4.1 client written in Rust, to PlayStation 5 consoles that run homebrew. It is a native title: no Linux and no Java on the console.

![Prospero Horizon on a PlayStation 5, in Hypixel's SkyWars lobby](docs/media/ps5-hypixel.jpg)

*On a PS5, in Hypixel's SkyWars lobby.* **Signing in with Microsoft and multiplayer work** since `v0.1.0-alpha.2`.

> **Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.** Not associated with Sony
> Interactive Entertainment or the Horizon project either. Please report problems with this port
> [here](https://github.com/canersin/prospero-horizon/issues), not to Horizon.

**The download has no Minecraft files in it.** You make them on a computer from your own copy of the game, once, and copy them to the
console. The steps are below.

## What you need

- A PS5 that already runs homebrew, with a loader that installs titles from `/data/homebrew` and lets them use `/data`. This port was
  tested on **one console, system software 14.23**, with kstuff, ShadowMountPlus and nexHEN. Others may work; nobody has tried yet.
- A way to copy files to the console: an FTP payload or a web file manager.
- Your own copy of **Minecraft: Java Edition**, and a Windows, macOS or Linux computer.
- About 1.5 GB free on the console.

## Install

### 1. Make the game files on your computer

1. Install the Horizon launcher from [playhorizon.dev](https://playhorizon.dev) and sign in with the Microsoft account that owns
   Minecraft: Java Edition.
2. Let it install its newest version for Minecraft **26.4.1**, and start the game once. Before the first start it prepares the game files.
3. Open the launcher's folder:

   | Computer | Folder |
   |---|---|
   | Windows | `%APPDATA%\horizon-launcher\versions` (paste it in Explorer's address bar) |
   | macOS | `~/Library/Application Support/horizon-launcher/versions` (Finder: Go → Go to Folder) |
   | Linux | `~/.local/share/horizon-launcher/versions` |

4. Open the newest version's folder, then `.local`, then `horizon-client`. On macOS and Linux `.local` is hidden: show hidden files with
   Cmd+Shift+. or Ctrl+H. The folder **`26.4.1`** in there is the one you need.

**Check it:** the `26.4.1` folder has a file `horizon-resources.json`, and `horizon-prepare.json` in it says `"output_version": 6`.
With another number this release may not start with those files.

### 2. Copy the title to the console

1. Download `PPSA99264.zip` from [Releases](https://github.com/canersin/prospero-horizon/releases) and unpack it.
2. Copy the folder `PPSA99264` to `/data/homebrew/`.

### 3. Copy the game files to the console

Copy the `26.4.1` folder to `/data/horizon/` and **rename it to `resources`**. Make `/data/horizon` if it isn't there.

It should look like this:

```text
/data
├── homebrew
│   └── PPSA99264                    ← from the download
│       ├── eboot.bin
│       ├── horizon-wasm-std.wasm
│       ├── sce_module
│       └── sce_sys
└── horizon
    └── resources                    ← your "26.4.1" folder, renamed
        ├── horizon-resources.json   ← must be exactly here
        ├── assets
        ├── data
        ├── worldgen
        └── …
```

Two mistakes to look for: `/data/horizon/resources/26.4.1/…` (one folder too deep), and a copy that stopped halfway. It is about 29,000
small files, so FTP takes a while.

Without FTP you can put the folder in the title instead, as `PPSA99264/resources`, before you copy the title. Keep such a copy to
yourself: those files are Mojang's.

### 4. Play

Start **Prospero Horizon** from the home screen. Its launcher asks for a player name and opens your worlds. The first start is slower than
the later ones.

**To update**, replace `/data/homebrew/PPSA99264`. Worlds, settings and game files are in `/data/horizon` and stay.

## If it doesn't start

- **"No game files"**: `/data/horizon/resources/horizon-resources.json` isn't there. Compare with the picture above.
- **It closes**: the reason is at the end of `/data/horizon/title.log`. The game's own log is `/data/horizon/logs/latest.log`.
- **It says it can't be started**: start your homebrew loader again, then the title.

To report a problem, open an [issue](https://github.com/canersin/prospero-horizon/issues) with your system software version, your loader
and `title.log`. **Never post anything from `/data/horizon/accounts`**: it holds sign-in tokens.

## What works

- Singleplayer worlds, drawn by the console's GPU through Vulkan at 4K
- Sound, on the television and on headphones plugged into the controller
- DualSense, Xbox controllers on a USB cable, USB keyboards and mice
- A launcher for the controller, with player profiles, worlds and skins
- Resource packs, shader packs and Horizon's WebAssembly mods, found and turned on in the launcher
- Signing in with Microsoft
- Multiplayer on online-mode servers, tried on hypixel.net. This is not the official client, and a server may not allow it: play by
  each server's rules, at your own risk

## What doesn't, yet

- **Local splitscreen** is written and not confirmed on a console. Each player needs a console user of their own.
- Native and Java mods, adaptive triggers, and Xbox controllers without a cable.

## Signing in with Microsoft

The launcher uses Microsoft's
[device code flow](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code): it shows a code, and the player
signs in on Microsoft's own website, on a phone or a computer: open [microsoft.com/link](https://www.microsoft.com/link), or scan the
QR code to get there, and type the code.

If the page says *"We're unable to complete your request … first party application"*, you scanned the QR code of `v0.1.0-alpha.1`. Open
microsoft.com/link by hand instead, or update.

- The app never sees or asks for a password. It is a public client and has no client secret.
- It asks for `XboxLive.signin` and `offline_access` only.
- It checks that the account owns Minecraft: Java Edition, and refuses to sign in one that doesn't.
- Tokens are sent only to Microsoft, Xbox Live and Minecraft services. They are kept as plain files in `/data/horizon/accounts`, so
  whoever can read the console's `/data` can use them. Signing out in the launcher deletes them.
- The port has its own application ID. It doesn't use Horizon's or any other launcher's. A fork of this port must register its own.

## Source and building

The first commit after this page's is Horizon's source as it was; the next one is the port, so its difference is what the port changes.
How it works and how to build it is in [docs/ps5.md](docs/ps5.md).

## Licences and credits

The source is under Horizon's licence, [LGPL-3.0-or-later](LICENSE), with the [third-party notices](THIRD_PARTY_NOTICES.md). The
download is linked with GPL-3.0 code, so it is distributed under the [GPL-3.0](LICENSES/GPL-3.0.txt).

- [Horizon](https://github.com/horizon-rust/horizon), which this is a port of
- [PS5_Vulkan](https://github.com/mihawk-99/PS5_Vulkan) and [PS5_PayloadSDK](https://github.com/mihawk-99/PS5_PayloadSDK), GPL-3.0, with
  [Mesa](https://mesa3d.org)'s RADV driver. `libc.prx` is PS5_Vulkan's generated one, not Sony's.
- [ps5-payload-sdk](https://github.com/ps5-payload-dev/sdk) and the PS5 homebrew community
- [ProsperoCraft](https://github.com/mateo-cogeanu/ProsperoCraft), which showed that Minecraft: Java Edition can run on the console

Minecraft is a trademark of Microsoft Corporation. PlayStation is a trademark of Sony Interactive Entertainment Inc.
