# Prospero Horizon

An unofficial, non-commercial port of [Horizon](https://github.com/horizon-rust/horizon), the open-source Minecraft: Java Edition
client written in Rust, to PlayStation 5 homebrew.

> **Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.** Not associated with Sony
> Interactive Entertainment or the Horizon project either.

It is in early development. This page describes the project; there is no download yet, and the port's source code will be published here
later.

## What works

- Singleplayer worlds, drawn by the console's GPU through Vulkan at 4K
- DualSense controllers, and USB controllers that speak the Xbox protocols
- Local splitscreen
- A launcher for the controller, with player profiles and resource packs

## In progress

- Signing in with a Microsoft account, and joining servers by name: written, waiting for the app's review and for tests on a console
- Sound
- Mods

## Signing in with Microsoft

The launcher uses Microsoft's
[device code flow](https://learn.microsoft.com/en-us/entra/identity-platform/v2-oauth2-device-code): it shows a code, and the player
signs in on Microsoft's own website, on a phone or a computer.

- The app never sees or asks for a password. It is a public client and has no client secret.
- It asks for `XboxLive.signin` and `offline_access` only.
- It checks that the account owns Minecraft: Java Edition, and refuses to sign in one that doesn't.
- The access is used for the player's own profile and to join servers in online mode. Tokens stay on the player's console and are sent
  only to Microsoft, Xbox Live and Minecraft services. Signing out in the launcher deletes them there.
- The port has its own application ID. It doesn't use Horizon's or any other launcher's.

## Minecraft's files

This repository has no Minecraft game files. Players prepare them on a computer from their own copy of the game.

## Credits

- [Horizon](https://github.com/horizon-rust/horizon) (LGPL-3.0-or-later), which this is a port of
- [ps5-payload-sdk](https://github.com/ps5-payload-dev/sdk) and the PS5 homebrew community
- [Mesa](https://mesa3d.org)'s RADV driver, in its PS5 port
- [ProsperoCraft](https://github.com/mateo-cogeanu/ProsperoCraft), which showed that Minecraft: Java Edition can run on the console

Minecraft is a trademark of Microsoft Corporation. PlayStation is a trademark of Sony Interactive Entertainment Inc.
