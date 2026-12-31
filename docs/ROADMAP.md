# <img src="logo.png" width="36" height="36" align="absmiddle" alt="Nyxara Logo" /> Developmental Roadmap

What is ticked is in **v1.0.3** or an earlier version. The [changelog](CHANGELOG.md) has the details.

<details>
<summary><strong>⏱️ Core Additions</strong></summary>
  
- [ ] Live In-Game Map/World Editor
- [ ] Grand Theft Auto V Texture Convertor for Grand Theft Auto VI
- [ ] Grand Theft Auto V Model Convertor for Grand Theft Auto VI
- [ ] Grand Theft Auto V Vehicle Convertor for Grand Theft Auto VI
- [ ] Audio & .awc / ADAT Converter
- [ ] .ttpf Texture Builder & Virtual Texture Packer
- [ ] Metadata & Handling Editor (Type 0x7a Binary Meta & PSO)

</details>

<details>
<summary><strong>🧹 Cleanup & Project Structure</strong></summary>

- [x] Complete the rebrand from `GTA6ModManager` to `Nyxara` throughout the codebase, window titles, build targets and `%APPDATA%` directory, including migration of existing user data.
- [x] Audit whether `index.html` is still required. It is: the interface is built from it with Vite.
- [x] Consolidate and reorganize source directories into `crates/`, `src/`, `src-tauri/`, `assets/` and `docs/`.
- [x] Fix the release updater and replace the outdated `4azm/Nyxara-Mod-Manager` endpoint.
- [x] Remove obsolete code, unused dependencies and legacy compatibility layers. Python, Qt and their libraries are gone.
- [ ] Standardize application configuration, logging and file path handling.
- [ ] Review build and release scripts to ensure reproducible builds.

</details>

<details>
<summary><strong>🍸 VODKA Integration</strong></summary>

- [ ] Fully transition to `VODKA` as the sole supported mod loader; remove `darner`, `VIctory`, `foxhound` and `Ocean Drive` adapters and presets.
- [x] Detect and remember the `vodka.exe` installation, and automatically launch it when starting the game through Nyxara.
- [ ] Detect `%LOCALAPPDATA%/VODKA` and automatically create missing directories on startup.
- [x] Route `.rpf` archives and loose game files to `%LOCALAPPDATA%\Nyxara\mods`, which `VODKA` is told about.
- [x] Route VISE plugins to `%LOCALAPPDATA%\Nyxara\plugins` and ViceHook `.asi` plugins to `mods`, with their configurations.
- [x] Route Lua mods to `%LOCALAPPDATA%\Nyxara\mods\scripts` and Luau scripts to `scripts`.
- [ ] Display the selected installation destination during mod installation and conflict checking.
- [x] Validate installation paths and warn about unsupported or incorrectly structured mod packages.
- [ ] Detect missing or incompatible VODKA installations and provide actionable error messages.

</details>

<details>
<summary><strong>🛡️ Bug Fixes & Stability</strong></summary>

- [x] Fix the squashed dropdown in *RPF Manager → Text → Language*.
- [ ] Audit all dropdowns, menus and popovers for sizing, positioning and clipping issues.
- [x] Fix selection lockups when switching between items in RPF Manager categories.
- [x] Log unhandled background-thread exceptions and application errors to `logs\crash_report.txt`.
- [x] Improve error handling for missing, corrupted or inaccessible game files.
- [x] Prevent UI freezes during long-running archive operations and asset scans.
- [x] Add cancellation and recovery handling for interrupted background operations.
- [ ] Ensure application shutdown safely terminates background tasks and releases file handles.
- [ ] Improve startup diagnostics and provide clearer error messages when dependencies or game files are missing.

</details>

<details>
<summary><strong>📦 RPF Manager & Archive Engine</strong></summary>

- [x] Improve RPF reading and writing, resource block allocation and asset preview pipelines.
- [x] Optimize archive indexing and file enumeration for large archives.
- [x] Skip re-scanning archives that are still downloading or being modified.
- [x] Delete `levels.rpf` scan checkpoints after successful scans to prevent 1 GB+ storage buildup.
- [x] Purge stale archive and texture caches once per application launch.
- [x] Handle temporary files that disappear during directory enumeration.
- [x] Improve archive modification and repacking reliability.
- [x] Add safer extraction and replacement handling with rollback support.
- [x] Improve progress reporting for archive scanning, extraction and repacking.
- [x] Support cancellation of long-running archive operations.
- [x] Add archive integrity checks and clearer reporting for malformed entries.

</details>

<details>
<summary><strong>🌎 3D World & Map Viewer</strong></summary>

- [x] Implement a fully navigable 3D world viewer using the game's own LODs, vegetation and skyline.
- [ ] Optimize world rendering to achieve a few dozen draw calls and a ~100 FPS target.
- [x] Support all 24 in-game weather types and hour-by-hour time selection.
- [x] Add visualization overlays for roads, paths, lighting, collision geometry and navigation meshes.
- [ ] Fix missing multi-model entries and truncated collision bounds.
- [x] Add *Fly Here*: a free-flight camera with `WASD` / `ZQSD`, `Space` / `C` and `Shift` boost controls.
- [ ] Stream the world in 128 m cells, prioritizing nearby cells and rendering distant cells as point clouds.
- [ ] Add an environment panel, live performance HUD and *Teleport* functionality for arbitrary `(X, Y)` coordinates.
- [x] Add *3D Here* / *3D Around* for displaying full-detail models within a 100 m radius.
- [ ] Build a 2D entity map with elevation-based coloring, model search and *Find Next Instance* functionality.
- [x] Add an Interiors section for browsing rooms, entities and entity sets directly on the map.
- [x] Implement camera presets, navigation controls and view reset functionality.
- [ ] Add visibility controls for individual world components and entity categories.
- [ ] Optimize world streaming, culling and memory usage for large-scale exploration.

</details>

<details>
<summary><strong>🧊 Models & 3D Preview</strong></summary>

- [ ] Build a drawable, fragment and dictionary viewer with orbit camera controls, LOD selection, model statistics and `.obj` export.
- [x] Improve model lighting using vertex normals and more accurate material properties.
- [ ] Display untextured models using a neutral grey material per material slot.
- [ ] Fix index buffer truncation on geometry exceeding 65,536 indices.
- [ ] Normalize `\` and `/` paths to ensure models and weapons correctly locate their associated textures.
- [ ] Add model hierarchy and component inspection.
- [ ] Display bounding boxes, skeletons, vertex counts, triangle counts and other mesh statistics.
- [x] Improve material assignment and texture resolution during model loading.
- [x] Add support for exporting additional model formats where practical.
- [ ] Improve preview performance when loading models containing multiple LODs and drawable components.

</details>

<details>
<summary><strong>🎨 Textures & Shaders</strong></summary>

- [x] Load colour maps from `data/ttdb/*.ttpf` (~352,000 textures, at their full size).
- [x] Draw decals, leaves and glass with their holes and transparency, from the game's own marks.
- [ ] Build a `#td` / `.ttpf` viewer with mipmaps, slices, cube maps, alpha channel inspection and PNG export.
- [x] Build an `fxdb` shader database browser.
- [x] Improve texture decoding, format detection and fallback handling.
- [ ] Add texture search by name, hash and archive location.
- [x] Display texture dimensions, format, mipmap count and other metadata.
- [ ] Improve texture caching and loading performance.

</details>

<details>
<summary><strong>🚗 Vehicles</strong></summary>

- [x] Support first colour recipes, recipe rims and tyres, specular paint and glass materials.
- [ ] Cache vehicle catalogue tables to reduce initial loading time to seconds.
- [ ] Add a dedicated vehicle preview with orbit camera and lighting controls.
- [ ] Display vehicle components, available extras and model metadata.
- [x] Improve vehicle material and texture assignment.
- [ ] Add support for inspecting vehicle variations and component configurations.

</details>

<details>
<summary><strong>🧍 Characters, Clothing & Animations</strong></summary>

- [ ] Build a wardrobe index with complete outfits, accurate skin tones and heeled foot-bend support.
- [x] Add a Clothes section displaying every garment by slot and cut on a 3D mannequin.
- [x] Support animations with the root motion of the game, so that sitting, lying and falling look right.
- [x] Keep clothes in shape while a character moves.
- [x] Support animations of map objects, such as wheels, fans, signs and drawbridges.
- [ ] Add a headless `--render` CLI for generating PNG renders of models and outfits.
- [x] Improve character model assembly and component attachment handling.
- [ ] Support character variations, clothing combinations and accessory previews.
- [x] Add strand-based hair and attached accessories.
- [ ] **Later:** Add posed previews and multi-tone paint.
- [x] Add animation browsing, timeline controls and animation preview tools.

</details>

<details>
<summary><strong>🔊 Audio & Sound Banks</strong></summary>

- [x] Read sound banks from `.awc` / `audio.rpf`.
- [x] Preview and play supported audio directly inside Nyxara.
- [x] Export audio as Ogg Opus or WAV.
- [ ] Display audio metadata, duration and channel information.
- [x] Add sound bank browsing, filtering and search.
- [ ] Improve handling of unsupported or corrupted audio entries.

</details>

<details>
<summary><strong>🎬 Cutscenes</strong></summary>

- [x] Support every story cutscene with its associated cast, played entirely in 3D.
- [x] Reconstruct cutscene scenes using the original game assets.
- [x] Support cutscene camera movements, character placement and animations.
- [ ] Add playback controls, timeline navigation and scene inspection.

</details>

<details>
<summary><strong>📝 Text & Localization</strong></summary>

- [x] Implement instant searching of English strings by text or label hash.
- [x] Support repacking translation tables larger than `1 MiB`.
- [x] Add language selection and translation table browsing.
- [ ] Improve string editing, filtering and bulk replacement.
- [ ] Preserve original table structure and metadata when exporting modified translations.
- [ ] Add validation for malformed or unsupported translation entries.

</details>

<details>
<summary><strong>🗃️ Game Data & Formats</strong></summary>

- [ ] Display `RBF0` and `PSO` records as searchable, expandable trees.
- [x] Support XML representation and export of `RBF0` and `PSO` records, and JSON for game data.
- [x] Improve binary structure inspection and field visualization.
- [ ] Add format validation and clearer reporting for unsupported records.
- [x] Support importing modified data where the underlying format permits it.
- [ ] Expand format documentation and internal structure definitions.

</details>

<details>
<summary><strong>⚡ Performance & Optimization</strong></summary>

- [ ] Profile memory usage across archive scanning, asset previews and world rendering.
- [ ] Reduce unnecessary allocations when processing large archives.
- [ ] Improve asynchronous loading and background task scheduling.
- [ ] Introduce more efficient caching for frequently accessed game assets.
- [ ] Optimize startup time and initial database indexing.
- [ ] Prevent duplicate asset decoding and redundant archive reads.
- [ ] Add performance diagnostics for identifying slow operations and memory bottlenecks.

</details>

<details>
<summary><strong>🧰 Developer Tools & Extensibility</strong></summary>

- [x] Add command-line options for common Nyxara operations.
- [x] Provide a structured logging and diagnostic export system.
- [ ] Improve internal format documentation and developer references.
- [ ] Introduce a reusable asset inspection API for internal tools.
- [x] Add automated tests for archive parsing, extraction and repacking.
- [x] Add regression tests for critical installation and deployment workflows.

</details>
