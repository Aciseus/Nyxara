# Nyxara's Rust part

| Crate | What it does | Uses |
| --- | --- | --- |
| `nyxara-core` | Archives: takes the keys from your own game, reads and writes tables of contents, reads, names, checks, rescues and builds archives | |
| `nyxara-formats` | What is in a file: textures, models, animations, sounds, videos, metadata, the map | core |
| `nyxara-index` | The list of every file and text in the game, kept in SQLite, searching it, and finding names for hashes | core, formats |
| `nyxara-engine` | The commands on top of these: listing, exporting, collecting, editing, archive mods, and answering many small questions | all three |
| `nyxara-loader` | `nyxara_mods.dll`, which lets the game open changed archives | |
| `nyxara-manager` | Everything else that Nyxara does apart from its window: mods, profiles, launchers, the shop, and what the page may ask for (`app`) | core |

The window itself is in `src-tauri`, the page in `src`. The manager starts `Nyxara.exe --engine` as a program of its own, so a damaged
file can never take the window with it, and no page waits for an archive.

Reading an archive and understanding a file are apart: `nyxara-core` gives the bytes of an entry and knows nothing about them;
`nyxara-formats` gets bytes and never opens an archive's table itself.

Every `use` names the crate it takes from, also inside that crate itself: `use nyxara_core::resource::value;`, never `crate::` or `super::`.
The one exception is `nyxara-manager/src/places.rs`, which the tests on GitHub also build by itself.

In the main folder:

```powershell
cargo test --workspace
cargo run --package nyxara -- --engine info "<archive>"
cargo run --package nyxara -- --engine index "<game folder>" --index game_index.db
cargo run --package nyxara -- --engine list "<archive>" --limit 20 --pretty
cargo run --package nyxara -- --engine search "<game folder>" "vestra|coupe" --index game_index.db --archive levels.rpf --limit 20 --pretty
cargo run --package nyxara -- --engine collect --help
```

The game's folder is only read. Parts by others are listed in `THIRD_PARTY_NOTICES.md`.
