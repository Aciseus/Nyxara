# Working on Nyxara

Read `CONTRIBUTING.md` and `LICENSE.md` first.

Nyxara is a [Tauri](https://tauri.app) program: Rust does the work, and the window shows a page made with React and Tailwind CSS. Vite
builds the page, Cargo the program.

## Run from source

You need [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 22 or newer, and Microsoft's C++ Build Tools.

```powershell
npm ci
npm run dev
npm run build:web
cargo test --workspace
```

`npm run dev` opens Nyxara with the page of the source: a change in `src` shows at once, one in Rust builds it again. `build:web` checks
the types and builds the page into `dist`; Cargo needs that folder.

The tests make their own computer: game folder, launchers and settings. No game is needed, and they never see the ones you have.

## Build Nyxara.exe

```powershell
npm run build
```

`target\release\Nyxara.exe` is the whole program: page, engine, mod loader and pictures are in it. It takes a few minutes.

The mod loader is in the program as a finished file. After a change to `crates\nyxara-loader`, run
`cargo build --release --package nyxara-loader` and copy `target\release\nyxara_mods.dll` to `assets`. `cargo test --package nyxara-loader` tries
it on a small stand-in for the game.

After adding or updating a library, run `npm run notices`, which writes the list of licences.

## Where things are

| Place | What it holds |
| --- | --- |
| `src\App.tsx`, `src\main.tsx` | The window's page: what is open, and news from the program |
| `src\pages`, `src\views` | What each page does, and how it looks |
| `src\viewer` | RPF Manager: 3D views, map, stage for characters, weapon parts, comparison, tools |
| `src\components` | Parts that several pages use, such as long lists that only draw what is seen (`Rows.tsx`) |
| `src\lib\words.ts` | Every sentence in English, Spanish and Russian; `docs\public_repo\translations\words.csv` has the same for translators |
| `src\lib\commands.ts` | Everything that the page may ask the program for. The list in `crates\nyxara-manager\src\app\commands.rs` has to match |
| `public` | Letters, icons and background pictures. `public\art`: shown in random order |
| `src-tauri` | The program: its window, tray, dialogs, the pages of mod sites, and how it starts |
| `crates\nyxara-manager\src\app` | What happens when the page asks for something |
| `crates\nyxara-manager\src\manager.rs`, `deployer.rs`, `ingestion.rs` | Installing mods and putting them in the game |
| `crates\nyxara-manager\src\runners.rs`, `session.rs`, `handover.rs` | Programs that run the game, starting them, and how each finds the mods in `%LOCALAPPDATA%\Nyxara` |
| `crates\nyxara-manager\src\places.rs` | Which folder of VODKA, larp or VISE a file goes into |
| `crates\nyxara-manager\src\finder.rs` | Finding the game, launcher and mods folders |
| `crates\nyxara-manager\src\catalog.rs`, `filters.rs`, `downloads.rs` | The mod sites, their categories, and downloads |
| `crates\nyxara-manager\src\archives.rs`, `gamefiles.rs`, `engine.rs` | RPF Manager: your changes, the lists, and talking to the engine |
| `crates\nyxara-manager\src\tests` | A made-up computer, and what Nyxara does on it |
| `crates\nyxara-core`, `nyxara-formats`, `nyxara-index`, `nyxara-engine` | Archives, what is in files, the list of the game, and the commands on top. See `crates\README.md` |
| `crates\nyxara-loader` | The mod loader, `nyxara_mods.dll`: the game opens changed archives instead of its own |
| `crates\nyxara-engine\examples\made_up_game.rs` | Makes a small game with invented files, for trying out RPF Manager without the real one |
| `docs\public_repo` | What the public repository on GitHub holds, `adapters\registry.json` included: the list of runner settings that the community maintains |
| `examples\import_hashes.sh` | Downloads the community's list of names to `data\extended.dict`. `Nyxara.exe --engine names build <game folder> --names <list> --add data\extended.dict` takes the names that fit |
| `examples\resolve_hashes.rs` | Finds the names of hashes in lists of names: `cargo run --release -p nyxara-core --example resolve_hashes -- --targets <hashes> --names <list>` |
| `examples\scan_labels.rs` | Lists the names inside the models of an archive in another: `cargo run --release -p nyxara-core --example scan_labels -- <archive> <number of the entry>` |
| `examples\discovery.sh` | Runs the engine over the whole game and keeps what it finds: `GAME_DIR=<game folder> ./examples/discovery.sh` in Git Bash |
| `docs\archive` | Older things: drafts of the pages, and the open source parts of the versions made with Python |

## Rules that keep it safe

- The game folder is only read. Changed archives are new files in the mods folder.
- The page has no access to the disk and none to the internet. It can only ask for what `commands.ts` names, and gets pictures and models
  through addresses that begin with `nyxara`.
- Whatever takes long runs outside of the window's thread, and what reads archives in a program of its own.

## Publish a version

The owner builds and publishes releases.

1. Change the version in `package.json` and `Cargo.toml`, and add a section with the same number to `CHANGELOG.md`.
2. Push to `main` and wait until *Tests* is green.
3. On GitHub, draft a release with a new tag of the same number, such as `v2.1.0`.
4. Attach `Nyxara.exe`, `SHA256SUMS.txt` and `THIRD_PARTY_NOTICES.txt`, then publish it. `(Get-FileHash Nyxara.exe).Hash.ToLower() + "  Nyxara.exe"` is
   the line for `SHA256SUMS.txt`.

The update check inside Nyxara needs a public repository, and the first two files under exactly these names.
