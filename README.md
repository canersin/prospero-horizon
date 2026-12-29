# Prospero Horizon

**English** · [Türkçe](README.tr.md)

An unofficial, non-commercial port of [Horizon](https://github.com/horizon-rust/horizon), the open-source Minecraft: Java Edition
26.4.1 client written in Rust, to PlayStation 5 consoles that run homebrew. It is a native title: no Linux and no Java on the console.

![Prospero Horizon on a PlayStation 5, in Hypixel's SkyWars lobby](docs/media/ps5-hypixel.jpg)

*On a PS5, in Hypixel's SkyWars lobby.* Since `v0.1.0-alpha.3` **the console downloads the game by itself**: no computer to prepare files on.

> **Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.** Not associated with Sony
> Interactive Entertainment or the Horizon project either. Please report problems with this port
> [here](https://github.com/canersin/prospero-horizon/issues), not to Horizon.

**One button installs Minecraft.** Sign in with the Microsoft account that owns Minecraft: Java Edition, press *Download the game*, and
the console gets the files from Mojang's own servers. This port's download has none of the game's code, art or sounds in it, only tables
of numbers and names worked out from the game.

## What you need

- A PS5 that already runs homebrew, with a loader that installs titles from `/data/homebrew` and lets them use `/data`. This port was
  tested on **one console, system software 14.23**, with kstuff, ShadowMountPlus and nexHEN. Others may work; nobody has tried yet.
- A way to copy files to the console: an FTP payload or a web file manager.
- A Microsoft account that owns **Minecraft: Java Edition**, and a phone or computer to sign in on.
- An internet connection for about 530 MB, and about 1.5 GB free on the console.

## Install

1. **Download [`PPSA99364.zip`](https://github.com/canersin/prospero-horizon/releases/download/v0.1.0-alpha.4/PPSA99364.zip)** and unpack it.
2. **Copy** the folder `PPSA99364` to `/data/homebrew/` on the console, so that `/data/homebrew/PPSA99364/eboot.bin` exists.
3. **Start Prospero Horizon** from the home screen and press **Download the game**. The first time it asks you to
   [sign in](#signing-in-with-microsoft), then goes on by itself.
4. **Play.** On the console it was tried on, the download took about 3 minutes and preparing the files about 10 seconds. This is needed once.

A download that stops, because you closed the title or the connection went, goes on where it was the next time.

**To update**, close the game and replace `/data/homebrew/PPSA99364`. Worlds, settings and game files are in `/data/horizon` and stay.

**From `v0.1.0-alpha.3` or older**: the title ID is new, so this version installs beside the old one. It finds your worlds, accounts and
game files by itself. When it works, delete the old `PPSA99264`; if you kept game files in its `resources` folder, move that folder to
`/data/horizon/resources` first.

<details>
<summary>Without internet on the console, or if you already copied the game files</summary>

Files prepared on a computer still work, and nobody who has them in `/data/horizon/resources` has to download again. To make them:

1. Install the Horizon launcher from [playhorizon.dev](https://playhorizon.dev), sign in, and start its newest version for Minecraft
   **26.4.1** once.
2. Open the launcher's `versions` folder: `%APPDATA%\horizon-launcher\versions` on Windows,
   `~/Library/Application Support/horizon-launcher/versions` on macOS, `~/.local/share/horizon-launcher/versions` on Linux. In the newest
   version's folder, open `.local`, then `horizon-client`.
3. Copy the `26.4.1` folder from there to `/data/horizon/` on the console and **rename it to `resources`**:
   `/data/horizon/resources/horizon-resources.json` must exist. `horizon-prepare.json` in it should say `"output_version": 6`.

It is about 29,000 small files, so this takes much longer than the download. Keep them to yourself: they are Mojang's.

</details>

## If it doesn't start

- **The download stops**: the launcher says why. Check the connection and the free space, then press *Download the game* again.
- **It closes**: the reason is at the end of `/data/horizon/title.log`. The game's own log is `/data/horizon/logs/latest.log`.
- **It says it can't be started**: start your homebrew loader again, then the title.

To report a problem, open an [issue](https://github.com/canersin/prospero-horizon/issues) with your system software version, your loader
and `title.log`. **Never post anything from `/data/horizon/accounts`**: it holds sign-in tokens.

## What works

- Downloading and preparing the game on the console
- Singleplayer worlds, drawn by the console's GPU through Vulkan at 4K
- Sound, on the television and on headphones plugged into the controller
- DualSense, Xbox controllers on a USB cable, USB keyboards and mice
- Local splitscreen: enter a world, then press a button on the second controller. Each player needs a console user of their own
- An animated launcher for the controller, with player profiles, worlds and skins
- An on-screen keyboard that moves and ticks in the hands, each of which the controller options turn off
- Resource packs, shader packs and Horizon's WebAssembly mods, found and turned on in the launcher
- Signing in with Microsoft
- Multiplayer on online-mode servers, tried on hypixel.net. This is not the official client, and a server may not allow it: play by
  each server's rules, at your own risk

## What doesn't, yet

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
