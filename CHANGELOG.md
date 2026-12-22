# <img src="logo.png" width="36" height="36" align="absmiddle" alt="Nyxara Logo" /> Changelog
# v1.0.1 — Major Stability Patches, Major Bug Fixes, Improved Tools & Reworked RPF Explorer: (12-22-2026)
### Additions
- **Tools Tab:** Added a dedicated Tools section to the RPF Manager, introducing ten new tools:
  - **Game Catalog Exporter:** Exports vehicles (25,059), weapons (2,910), characters (2,715), clothes (1,290), vehicle parts (3,512), paints (285 vehicle colours), and shop files (132) as individual CSV files or a single JSON file.
  - **Build Comparison:** Creates snapshots of the game containing 1.64 million files, English text, and native references used by scripts. Each snapshot takes approximately 12 seconds and 280 MB. Compare snapshots after game updates to identify added, removed, and modified files, scripts, natives, and text.
  - **Native Reference Finder:** Lists all 6,800 natives referenced by 746 scripts, including every script that calls a particular native. Native names are retrieved from the native table in the game directory.
  - **Script Explorer:** Displays scripts as both raw listings and readable pseudocode, including their native references. Both formats can be saved.
  - **3D Asset Viewer:** Opens any model directly by name.
  - **Texture Toolkit:** Search and preview textures, inspect their dimensions, formats, and mipmap levels, export as PNG or DDS, or replace them with custom images automatically resized to fit and added to Your Mod.
  - **Audio Toolkit:** Browse and preview sound banks, with options to export individual, selected, or all audio files as WAV.
  - **Resource Inspector:** Displays file types, sizes, resource headers, and initial bytes. PSO, RBF0, and PSIN data can also be displayed as XML.
  - **Map Editor:** Lists objects placed within `.zmap` files. Supports moving, rotating, resizing, changing models, copying, and hiding objects, with modifications saved to Your Mod.
  - **Mod Packaging:** Analyses folders containing loose mod files and identifies which archives and nested archives need rebuilding. Only affected archives are rebuilt. Supports direct installation or exporting as a ZIP file.
    
- **Translations & Documentation:**
  
  - Added Spanish and Russian translations for the Tools tab, introducing 117 new translated lines.
  - Added a dedicated Tools icon.
  - Added a Tools section to the guide and README.
- **Additional Features:**
  - Audio now lists 7,162 sound banks.
  - Clothes now support displaying individual colourways.
  - Added automatic cleanup that removes leftover files from previous Nyxara runs.
  - Added new RPF Manager sections: Clothes, Animations, Cutscenes, and Interiors.
  - Reworked the Map system with a 3D world, level-of-detail support, coloured terrain, 24 weather types, and additional layers and viewing modes.
  - Collision visualisation now displays collision shapes alongside triangles.
  - Character models now display clothing, faces, and hairstyles.
### Fixed
- **Weapon Textures:** Fixed pistols and rifles appearing as dark, blank blocks because their base models were only stand-ins. The engine now assembles each weapon from its individual components, including receivers, barrels, grips, stocks, sights, and magazines, with their corresponding textures. This works in both the Weapons tab and 3D Viewer.
- **Duplicate Weapons:** Fixed weapons appearing twice when a mod in the game directory contained a secondary copy of `weapons.rpf`. Each weapon is now listed once, using the game's original archive.
- **Audio Tab & GitHub Link:** Fixed the empty Audio tab and outdated 4azm GitHub link, which originated from an older `dist\Nyxara.exe` (version 2.1.4) that was not built from the current source. The GitHub button now correctly opens `https://github.com/Aciseus/Nyxara/releases`. The new executable includes both fixes.
- **Map Editor Copies:** Fixed duplicated map objects affecting the indices of subsequent entries. Copies are now placed at the end of their respective lists, preserving existing indices.
- **UI Interaction:** Fixed consecutive row clicks occasionally failing. Clicking one row after another now works consistently.
- **Archive Handling:** Fixed archives being repeatedly read while they were still being written.
- **Model Loading:** Fixed missing model attributes causing the application to unexpectedly close.
- **Index Logging:** Fixed excessive index log growth, which could reach approximately 1 GB. The index log is now cleared after a full read.
### Improved
- **Sorting:** Standardised alphabetical sorting throughout Nyxara, with natural numeric ordering (e.g. `aim_2` before `aim_10`). Applied across files, groups, characters, clothes, clips, scenes, and text entries within each loaded page.
- **3D Model Viewing:** Improved model positioning in narrow viewing areas. Long models are now automatically moved back until they fit within the available view.
- **Mod Installation:** Installing a mod no longer unnecessarily rebuilds the map.
- **Menus:** Improved menu sizing so the longest entries fit correctly.
### Changed
- Updated the application version to **v1.0.1**.
- Standardised application naming under **Nyxara**, including the data folder, manifest, and loader.
- Updated the update source to `Aciseus/Nyxara`.
- Renamed the engine executable to `assets\nyxara_engine.exe`.
- Moved `Nyxara.exe` into the main application directory.
- Updated build notes and `.gitignore` to reflect the new directory structure.
- Updated the Play button to launch the game through the user's configured launcher.
### v1.0.1 Feature List
- Profiles and modpacks.
- Mod conflict viewing and merging.
- Crash Finder, which tests half of your installed mods at a time to help identify problematic mods.
- Launcher hand-over.
- Mod websites and update support.
- RPF Manager with the following sections:
  - Explorer
  - Vehicles
  - Characters
  - Clothes
  - Weapons (assembled)
  - Animations
  - Cutscenes
  - Audio
  - Text
  - Shaders
  - Map (3D)
  - Interiors
  - Mining
  - Tools (10 dedicated utilities)
- Archive mod support, including editing, replacing, and installing.
- English, Spanish, and Russian language support.
### Known Limits & Unfinished Work
- **Map Editor:**
  - Objects cannot be directly deleted from map files. The Hide function instead moves them far underneath the map.
  - Objects containing additional data (such as lights and doors) can only be copied when the last object in the file contains the same type of data. Otherwise, Nyxara displays an explanation.
  - Map Editor modifications have not yet been tested inside the actual game.
- **Not Tested End-to-End:**
  - Texture replacement, catalog exporting, and Mod Packaging all require file dialogs. The underlying functionality was tested, but the complete file-dialog workflows were not tested from beginning to end.
- **Script Explorer:**
  - Pseudocode is intended for reading and analysis, not recompilation.
  - Long scripts display their first 1.5 MB, while the Save function exports the entire script.
- **Missing Game Names:**
  - Only 1,280 of 357,115 textures have names. The remaining textures must be searched by their numerical identifiers.
  - Shop items do not have available names, so the catalog exporter lists their corresponding shop data files instead.
- **Previously Unfinished Features:**
  - Jason's face remains unfinished because 2,114 of 2,140 heads do not have a named face texture.
  - Terrain blending has not yet been implemented.
- **Text Sorting:**
  - Text sorting currently applies to each loaded page rather than sorting the entire 11-million-row table simultaneously.
- **Build Environment:**
  - Visual Studio's C++ build tools were no longer available on the development PC.
  - To build the engine, Rust's GNU toolchain and a small helper installed in a temporary directory were used.
  - Rustup also updated itself to version 1.29.4.
---
### v1.0.0 — Initial Release: (12-18-2026)
Initial Release of the Nyxara Multi-Purpose Modding Tool.

## Updatelog

- Initial Release
