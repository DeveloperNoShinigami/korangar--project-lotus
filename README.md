<img align="left" alt="" src=".github/logo.png" height="130" />

# [Korangar](https://github.com/vE5li/korangar)

<br clear="left" />

> ## Project Lotus fork (Korangar client)
>
> This fork is the game client of **Project Lotus**. The project restores Ragnarok Online's mechanics on a modern stack, where AI agents take part as players and GM assistants (later NPCs, monsters and bosses), and where every tool can be operated by any AI agent through [MCP](https://modelcontextprotocol.io).
>
> | Repository | Role |
> |---|---|
> | **korangar--project-lotus** (this repo) | Game client: player build, and a dev build with MCP |
> | [rathena_2026](https://github.com/DeveloperNoShinigami/rathena_2026) | Game server |
> | [openkore--agent](https://github.com/DeveloperNoShinigami/openkore--agent) | AI agent players and GM assistants (connect as normal players) |
> | [GRFEditor---Agent](https://github.com/DeveloperNoShinigami/GRFEditor---Agent) | Client archive tool with MCP |
> | [ActEditor--Agent](https://github.com/DeveloperNoShinigami/ActEditor--Agent) | Sprite animation tool, MCP planned |
> | [RagnarokSDE---Agent](https://github.com/DeveloperNoShinigami/RagnarokSDE---Agent) | Server database tool, MCP planned |
>
> **Goals:**
> - Fully restore RO mechanics (NPCs, systems, content) on Korangar's existing architecture, continuing where upstream stopped, while staying compatible with rAthena.
> - **Two builds from one codebase:**
>   - **Player client:** the normal build, with no MCP code and no extra ports.
>   - **Dev client:** built with the compile-time Cargo feature `mcp` (port `17424`). It lets agents log in with a player or GM account to test mechanics, drive the game and take screenshots. See [mcp/README.md](mcp/README.md).
> - OpenKore agent players are server-side players, so any client, dev or player, sees them like other players; no client changes are needed for that.
>
> | Build | Command (Windows: from a `vcvars64` shell with NASM on `PATH`) |
> |---|---|
> | Player | `cargo build --release` (no MCP code, no extra port) |
> | Dev | `cargo build --release --features mcp` (implies `debug`) |
>
> Run either with `korangar\` as the working directory (`cd korangar` then `..\target\release\korangar.exe`).
>
## Game files you need

Korangar does not ship the original game files. To run it you need:

1. A **2022 kRO client** whose `data.grf` and `rdata.grf` are GRF version 0x200.
2. The contents of the `Renewal\` folder (`data\` and `System\`) of [llchrisll/ROenglishRE](https://github.com/llchrisll/ROenglishRE/tree/f0aa39740f3506655d6052739005d74e017a5bcc) **at commit `f0aa39740f3506655d6052739005d74e017a5bcc`**, copied over that client. The project's current version does not work.
3. Optional, for music: the client's `BGM\` folder copied to `korangar\BGM`.

Then tell Korangar where that client folder is, in one of two ways:

- set the environment variable `KORANGAR_CLIENT_DIR` to the folder, or
- put the folder path on the first line of `korangar\client\client_dir.txt` (UTF-8; create the `client` folder if it is not there).

Korangar lists missing files when it starts. The full list of files it reads from the client folder, with their sources and SHA-256 hashes, is [`client_files.ron`](korangar/archive/data/korangar/client_files.ron). If you downloaded the translation project as a ZIP, the log shows about 25 "differs" warnings: only the line ends differ and they are harmless.

Korean text is drawn with Windows' own Korean font (Gulim), so on another PC it can sit 1-2 px differently.

## Set up and play

Windows 10 or 11 (64 bit) is the only system this fork is tested on. You need the game files above and a server.

### The easy way: the ready-to-play download

1. Download the game (`Korangar-Classic-....zip`) and the server (`Korangar-Classic-Server-....zip`) from the [latest release](https://github.com/DeveloperNoShinigami/korangar--project-lotus/releases/latest) and unzip both.
2. Copy your 2022 Ragnarok client into the `RO` folder of the game, then the English translation (`data` and `System`) over it.
3. Double-click `Start Server.bat` in the server folder and wait for "The server is ready". The first start sets up its database by itself.
4. Double-click `Play.bat` in the game folder.
5. Log in as described under [Play](#5-play) below. Click your character, then the pink Poring on the right to enter the world.

To play on someone else's server, skip the server download and enter its address in `archive\data\sclientinfo.xml`.

`READ ME FIRST.txt` in the download has the same steps with more detail.

The rest of this section is for building the client yourself.

### 1. Install the build tools

- [Git](https://git-scm.com/downloads/win)
- [Rustup](https://rustup.rs/). It fetches the right Rust version (`nightly-2026-02-01`) by itself.
- Visual Studio Build Tools with **Desktop development with C++** and the **C++ ATL** component
- [NASM](https://www.nasm.us/) and [slangc](https://github.com/shader-slang/slang/releases), both on your `PATH` (tested with NASM 2.16.03 and slangc 2026.20)

### 2. Start a server

The client only speaks packet version **20220406**, so use [rathena_2026](https://github.com/DeveloperNoShinigami/rathena_2026), which is set up for it. Its README explains the database, the settings and how to start it.

The client's server list is `korangar\archive\data\sclientinfo.xml`. Its first entry, `Local rAthena`, is a server on your own PC (`127.0.0.1:6900`). To play on another PC's server, change that address.

### 3. Build the client

Open the **x64 Native Tools Command Prompt for VS** and run:

```bat
git clone https://github.com/DeveloperNoShinigami/korangar--project-lotus.git
cd korangar--project-lotus
cargo build --release
```

### 4. Point it to your game files

```bat
mkdir korangar\client
echo C:\path\to\your\RO client> korangar\client\client_dir.txt
```

### 5. Play

```bat
cd korangar
set WGPU_BACKEND=dx12
..\target\release\korangar.exe
```

Always start it from the `korangar` folder. `WGPU_BACKEND=dx12` picks DirectX 12; the default (Vulkan) ran out of memory on one of our test PCs.

The first login creates your account: type the name you want followed by `_m` (male) or `_f` (female), and a password. After that, log in with the name without the ending. Do not reuse a real password: a password saved in the client is stored as plain text.

### If something goes wrong

| What you see | What to do |
|---|---|
| A "Missing" message at the start | The folder in `client_dir.txt` is wrong, or the translation files were not copied over the client. The message lists the files. |
| A message about the GRF version | Your RO client is too new. It must be a 2022 client with GRF version 0x200. |
| Korean names, missing buttons or window frames | The translation files are missing, or not the version named above. |
| The game closes at the start | Set `WGPU_BACKEND=dx12` as shown above. |
| Login fails | Check that the login, char and map servers are running and that `new_account: yes` is set on the server. |

> Upstream: [vE5li/korangar](https://github.com/vE5li/korangar). The original README follows.

[![Build](https://github.com/ve5li/korangar/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/ve5li/korangar/actions?query=workflow%3ABuild)
[![Tests](https://github.com/ve5li/korangar/actions/workflows/tests.yml/badge.svg?branch=main)](https://github.com/ve5li/korangar/actions?query=workflow%3ATests)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](https://opensource.org/licenses/MIT)
[![Discord](https://img.shields.io/discord/1010572689536204931?label=discord)](https://discord.gg/2CqRZsvKja)

Korangar is a next-gen Ragnarok Online client written in Rust. It features real-time lighting with drop shadows. It adds a completely new and very customizable user interface and removes limitations of the official client, such as the fixed aspect ratio. It also supports Linux, Windows and MacOS!

##### Screenshot of the current state
![geffen](.github/geffen.png)

## 🚀 Running

> [!IMPORTANT]
> Korangar is still very early in development and is anything but feature-complete.

If you want to try it out for yourself, check out the [Installation page](wiki/Installation.md).

## 🔧 Troubleshooting

If you're running into issues while setting up or running Korangar please check the [Troubleshooting page](wiki/Troubleshooting.md). In case your issue is not listed feel free to [create an issue](https://github.com/vE5li/korangar/issues/new) or use the dedicated `support` channel on our [Discord server](https://discord.gg/2CqRZsvKja).

## 🤝 Contributing

This is a very ambitious project and we are always looking for contributors. If you are interested, please read [this page](wiki/Contributing.md).

## 🔥 Updates

There is a dedicated channel for `updates` on our [Discord server](https://discord.gg/2CqRZsvKja). If you want to stay up to date with development or see recent changes, go check it out!

## 📦 Packages

We try to keep the project as modular as possible by splitting the codebase into individual crates. All the crates prefixed with `ragnarok-` are **independent of Korangar and have no dependencies on it**.

We encourage everyone to use these crates for their own Ragnarok Online related projects and contribute back if they want to.
