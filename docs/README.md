 <div align="center">
  <img src="logo.png" width="96" alt="Nyxara" />
  <h1>Nyxara</h1>
  <p><strong>A Multi-Purpose Toolkit for Grand Theft Auto VI on PC.</strong></p>
  <p>Install mods, manage load orders, explore RPF archives, inspect game assets, and build your own modpacks.</p>
  <p><a href="https://github.com/Aciseus/Nyxara/releases">Releases</a> · <a href="docs/GUIDE.md">Guide</a> · <a href="CHANGELOG.md">Changelog</a> · <a href="ROADMAP.md">Roadmap</a> · <a href="https://github.com/Aciseus/Nyxara/issues">Issues</a> · <a href="https://discord.gg/f9JUJtbqaJ">Discord</a></p>

  [![License: Proprietary](https://img.shields.io/badge/License-Proprietary-8b5cf6)](LICENSE.md)
  [![Status: early development](https://img.shields.io/badge/Status-Early%20Development-e69b35)](ROADMAP.md)
  [![GTA VI: 1.0.2.1](https://img.shields.io/badge/GTA%20VI-1.0.2.1-e5484d)](#what-is-nyxara)
  [![Platform: Windows 10 | 11](https://img.shields.io/badge/Platform-Windows%2010%20%7C%2011-0078D6)](#installation)
  [![Built by Aciseus](https://img.shields.io/badge/Built%20By-Aciseus-64748b)](https://github.com/Aciseus)
</div>

<!-- Hero image: replace with a screenshot or short GIF of Nyxara's main window -->
<p align="center"><img src="https://placehold.co/1720x860/ffffff/ffffff/png" width="860" alt="Nyxara's main window: the installed mods list with load order, profiles and the RPF Manager" /></p>

> [!WARNING]
> Nyxara is in early development. Releases are available on the [releases page](https://github.com/Aciseus/Nyxara/releases) (not code-signed yet). Read the [licence](LICENSE.md) and [CONTRIBUTING](CONTRIBUTING.md) before contributing.
>
> Everyone who contributes is credited.

## What Is Nyxara

Nyxara is a desktop mod manager and asset toolkit for Grand Theft Auto VI on PC. One app covers the whole job: finding mods, installing them, ordering them, sorting out conflicts, and opening the game's own archives to look inside or build mods of your own.

It runs on 64-bit Windows 10 and 11, and it's a single portable `.exe`, built with Rust, Tauri, React, and Tailwind CSS. The current version is **v1.0.3**; the [changelog](CHANGELOG.md) lists what is new.

| Game | Support |
| ------ | ----------------- |
| GTA VI | Supported |
| GTA V | Not Yet Supported |
| GTA IV | Not Yet Supported |
| RDR 2 | Not Yet Supported |

## Installation

1. Download [Nyxara.exe](https://github.com/Aciseus/Nyxara/releases).
2. Double-click it.

That's it. There's nothing to install, no other file to download and no command to run.

Nyxara shows its pages with Microsoft Edge WebView2, which Windows 11 and an updated Windows 10 already have. If it's missing, Nyxara tells you where to get it.

Because the file isn't signed, Windows may show "Windows protected your PC" the first time. Choose *More info*, then *Run anyway*. Nyxara then asks for the folder that contains `game_scarlett_master.exe`. You can install mods before choosing it, but you can't play until you do.

### Launchers

To play, you also need a program that runs the game. Nyxara finds these by itself and shows each of them your mods:

| Program | How it gets your mods |
| --- | --- |
| VODKA, larp | They are told about Nyxara's mods folder |
| VIctory, darner, VISE | They get links to the files, which take no extra room |

Your mods are kept in `%LOCALAPPDATA%\Nyxara`. Nyxara never writes into the game folder.

## A Look Inside

<!-- Replace each image with a real screenshot; keep the captions or adjust them -->
<table>
  <tr>
    <td width="50%"><img src="https://placehold.co/800x450/ffffff/ffffff/png" alt="The mods list with load order and settings" /><br /><sub><b>Mods</b>: install from <code>.zip</code>, <code>.7z</code> and <code>.rar</code> files or by dragging them in, set the load order, edit settings, and undo the last deployment.</sub></td>
    <td width="50%"><img src="https://placehold.co/800x450/ffffff/ffffff/png" alt="Mods from two sites in one list" /><br /><sub><b>Browse</b>: GTA6-Mods.io and GTA6-Mods.fr in one list. Updates keep your edited settings.</sub></td>
  </tr>
  <tr>
    <td><img src="https://placehold.co/800x450/ffffff/ffffff/png" alt="Profiles and modpack sharing" /><br /><sub><b>Profiles</b>: keep separate sets of mods and share them as a modpack.</sub></td>
    <td><img src="https://placehold.co/800x450/ffffff/ffffff/png" alt="Two mods changing the same file" /><br /><sub><b>Conflicts</b>: see which mods change the same file, and combine their edits.</sub></td>
  </tr>
  <tr>
    <td><img src="https://placehold.co/800x450/ffffff/ffffff/png" alt="The RPF Manager showing a model in 3D" /><br /><sub><b>RPF Manager</b>: browse game archives, fly over the map, see models with their real materials, play animations and cutscenes, listen to sounds and search all game text.</sub></td>
    <td><img src="https://placehold.co/800x450/ffffff/ffffff/png" alt="Crash help narrowing down a broken mod" /><br /><sub><b>Crash help</b>: find the mod that breaks the game by testing half of your mods at a time.</sub></td>
  </tr>
</table>

### In the RPF Manager

- **Explore**: every file of the game, vehicles, weapons, characters, clothes, interiors, sounds, text and shaders.
- **Look**: models in 3D with materials, normal maps, glass, hair and fur, and weapons put together from the parts you choose.
- **Export**: models as glTF or OBJ, hair as Alembic, textures as PNG or DDS, sounds as WAV, and game data as XML or JSON.
- **Change**: edit or replace files, compare them with the game's own, and install them as a mod. The game's archives are never written to.
- **Tools**: twelve of them, such as the Map Editor, Texture Toolkit, Script Explorer, Build Comparison, Bulk Export and Mod Packaging.

Nyxara speaks English, Spanish and Russian. [The guide](docs/GUIDE.md) explains each part.

> [!NOTE]
> Nyxara has been tested with real Grand Theft Auto VI game files. Bulk Export is new and has only been tested with made-up ones so far. If you encounter any issues, please [open an issue](https://github.com/Aciseus/Nyxara/issues).

## Privacy

Nyxara has no accounts and sends no usage data. It only goes online to:

- Contact the mod sites when it starts and when you use Browse.
- Contact GitHub for mods, updates, and the list of file names for the RPF Manager.

Everything stays on your machine: settings, profiles and logs in `%APPDATA%\Nyxara`, and your mods in `%LOCALAPPDATA%\Nyxara`.

## Contributing

You can change code, report problems, suggest ideas, correct translations, and improve the guide. [CONTRIBUTING](CONTRIBUTING.md) shows how.

Questions are welcome on [Discord](https://discord.gg/f9JUJtbqaJ). Security issues go through [SECURITY.md](SECURITY.md).

## Licence

Nyxara is **proprietary, source-available software**. The source code is visible so the community can contribute, and the software is free to use. All rights belong exclusively to **[Aciseus](https://github.com/Aciseus)**. You may **not** claim authorship or ownership of it, sell it, or redistribute the software or its code. See [`LICENSE.md`](LICENSE.md) for the full terms. Open-source components included in Nyxara are listed in [`THIRD_PARTY_NOTICES.md`](THIRD_PARTY_NOTICES.md).

Nyxara is an unofficial fan project, not affiliated with, endorsed by or sponsored by Rockstar Games or Take-Two Interactive. Grand Theft Auto and related names are trademarks of their respective owners. Nyxara ships no game files.
