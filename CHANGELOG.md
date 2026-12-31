# <img src="logo.png" width="36" height="36" align="absmiddle" alt="Nyxara Logo" /> Changelog
# v1.0.3 — Animation Viewer & Cutscene Fixes: (12-31-2026)
### Fixed
- **Clothes in Animations:** Fixed shirts, hems, shorts, trousers, and skirts tearing into long points or folding up while an animation or a cutscene plays.
- **Skin Through Clothes:** Fixed arms, bellies, and waistbands coming through shirts and sleeves while a character moves.
- **Arms:** Fixed the gap between the sleeves and the forearms of Jason, Lucia, and three other characters.
- **Folded Bodies:** Fixed characters folding up with clips that only add to another movement, such as the effort in the gym.
- **Moving Objects:** Fixed wheels, fans, and signs standing still while their clip plays, and their parts lying in the wrong place in the 3D view.
- **Double Parts:** Fixed objects showing a part twice, once moving and once standing still, such as the wheel of the wind pump and the stripes of the barber pole. The second one is how the object looks when it is damaged.
- **Helper Shapes:** Fixed plain shapes in the 3D view that the game never shows, such as those in buildings, signs, and pools.
- **Ferris Wheel:** Fixed the Ferris wheel not showing, because it has more pieces than Nyxara allowed.
- **Object Clips:** Fixed clips of map objects showing a length of up to nine hours and not moving.
- **“Nothing in this clip moves a body”:** Fixed this message for about 3,000 clips that can be shown:
  - **Signs, Screens & Water:** Neon signs, LED boards, screens, conveyor belts, and waterfalls now play. Their light and pictures run over the model as in the game.
  - **Recorded Drives:** Clips with the steering and pedals of a vehicle, whose names end in `_input`, now play the drive that they belong to.
  - **Clearer Messages:** Clips that cannot be shown now say why, such as those that only hold values for the game.
- **Missing Clips:** Fixed clips with very short names, such as `0` or `-90`, missing from the list.
- **Missing Characters:** Fixed Kat and Wax missing from cutscenes, because their names are so short.
- **Clips With the Same Name:** Fixed the first one always playing. They now have names of their own, such as `from_standing@lw_to_lw/idle_transition`.
- **Jerky Movement:** Fixed cutscenes showing only half of the game's 60 pictures a second.
- **Wrong Pictures:** Fixed bodies twisting for a moment in cutscenes where a recording of the game has a single wrong picture.
- **Cutscenes:**
  - **Places & Sizes:** Fixed Jason, Lucia, and most other characters standing beside where they belong, from a few centimetres to several metres. They now have their real height and place, so they sit on their chairs, and hold their phones, mugs, and weapons.
  - **Camera Cuts:** Fixed bodies and cameras sliding from one shot into the next, and cameras starting again from the beginning after a cut.
  - **Cameras:** Fixed cameras playing in the wrong order or missing, a camera held by a character being taken for the camera of the scene, and the view angle changing in steps.
  - **Doubles:** Fixed the same character standing in a scene twice.
  - **Hidden Things:** Characters and things are no longer seen while the game hides them.
  - **Missing Things:** Added about 3,000 things that were missing, such as those held in hands.
  - **Between Sections:** Fixed the picture going away between two sections. The next one is loaded ahead.
  - **Crash:** Fixed an error when a cutscene was drawn before its first camera was there.
- **Older Nyxara Still Open:** Starting Nyxara while another version is open only brought the other one up. Nyxara now says which version is still open, and where it is.
### Improved
- **Exports:** Models saved with a clip that is playing have the same corrections, and the exact times of the game.
### Changed
- Updated the application version to **v1.0.3**.
- Nyxara reads the list of cutscenes once more when *Cutscenes* is opened for the first time.
### Known Limits & Unfinished Work
- **Skirts & Deep Bends:** The game moves skirts and some small bones of clothes and muscles by itself, and no clip has these movements. Skin can still show through in places, such as a calf at the hem of a long, tight dress.
- **Faces:** Faces do not move yet.
- **Televisions:** Many clips of televisions move the picture of a broken screen, which the model of the television does not have. The screen stands still there, and Nyxara says so.
- **Not Shown:** About 750 characters and things of the cutscenes, mostly weapons, have a model without a known name. They are listed under *Not shown*.
---
# v1.0.2 — Rebuilt in Rust & Tauri, Real Materials, Hair & Fur, Bulk Export & WinError 5 Fixes: (12-28-2026)
### Additions
- **3D View:**
  - **Real Materials:** Weapons and clothes are painted from the game's own material layers, including brass, copper, wood, polymer, blued steel, stainless steel, fabric, and leather, with their fine pattern, trims, and prints.
  - **Metal & Roughness:** The 3D view uses how rough and how metallic each surface is, so metal shines.
  - **Normal Maps:** Grips, stitches, screws, grain, and rounded edges catch the light on weapons, vehicles, characters, props, and buildings.
  - **Sharp Textures:** Textures stay sharp when seen from the side. *Preview quality* on *High* shows them at their full size; before, 2048 pixels were the most.
  - **Glass, Holes & Decals:** Nyxara follows the game's own mark for whether a surface is solid, has holes, is see-through, or lies on another one.
  - **Vehicle Colours:** Vehicles show the colours of their body, seats, trims, engine, tyres, and rims, from the game's own palette and recipes.
  - **Weapon Wear:** *As new*, *Used*, and *Worn* choose how worn a weapon is. Edges and scratches are rubbed bare, and dirt sits in the grooves.
  - **Painted Marks:** Painted marks on weapons are shown, such as the red dot of a safety, and engravings have their own colour, roughness, and metal.
  - **Road Signs:** Road signs show their words.
- **Characters & Animals:**
  - **Hair:** Added brows, lashes, short cuts, and most plaits. Hair is grown from the game's finest strands, follows its own bones, lies flat under hats, and has its own colour from root to tip.
  - **Hair Roots:** Added the painted scalp under short cuts and between plaits, faded sides, stubble, and the shade under brows and beards.
  - **Animal Fur:** Animals have fur in the colours and markings of their own coat.
  - **Accessories:** Characters wear their jewellery, piercings, glasses, hats, watches, stockings, and tights.
- **Animations & Cutscenes:**
  - An animation plays on what it was made for: a person, the right animal, or the object. A clip without a known model says so.
  - A cutscene shows everybody and everything in it at once, one section after the other, through the scene's own cameras. Whatever the game names no model for is listed under *Not shown*.
- **New Tools:**
  - **Bulk Export:** Saves everything of one sort from the whole game, with a list of it: films, game data as JSON, tables as XML, the list of textures, height maps, walking maps, vehicles, weapons, clothes, world data, lists (tattoos, shops, number plates, liveries), sound data, dialogue, fonts, subtitles, texture users, weather and light, the model list, breakable things, and cloth.
  - **Name Finder:** Finds the words behind the numbers in the game's files. Nyxara does this once by itself after it has read your game, and you can add a list of your own.
  - **Compare:** In *Your mod*, shows a changed file beside the one of your game, for models, pictures, texts, and sounds.
  - **Put Together:** Chooses which part sits in each slot of a weapon and lists the game's own presets. *Save this weapon* saves it that way.
- **Exports:**
  - *Save as OBJ* writes a model with its materials and pictures, and keeps the colours of vehicles and which surfaces are see-through.
  - *Save as glTF* saves models with their bones and the clip that is playing, the things of a map file, and whole interiors.
  - *Hair as cards* and *Only the hair* (lines in glTF, or Alembic) for characters.
- **Mod Cards:** Added *Waits for the game*, *Not this mod*, and *Needs your launcher*.
- **Reading Files:**
  - Textures show red, green, blue, and alpha alone, and each smaller level. More texture forms can be shown.
  - Game data can be saved as JSON, and more of its fields and choices have names. Movement networks, material presets, and sound data can be read as JSON.
  - Height maps can be saved with 16 bits, walking maps with their roads apart, and `fallback_heightmap.dat` as a picture.
  - Videos show their size, length, and sound tracks, and sound banks show the names of known sounds.
  - `Nyxara.exe --engine rescue` gets files out of an archive with a damaged table of contents, and `inspect` says what is wrong with it.
- **Translations & Documentation:** All new messages are in English, Spanish, and Russian. Restored 225 missing sentences in `docs/words.csv`.
### Fixed
- **WinError 5 — Switching Profiles:** Fixed *[WinError 5] Access is denied* and *[WinError 32]* when Nyxara's own folder was chosen for *Save games for each profile*. Folders like that are now refused with an explanation, a wrong one is switched off at the next start, and no half-finished `Nyxara.new` copy stays behind.
- **WinError 5 — Installing Mods:** Fixed one file in use stopping every other mod from being installed. A loaded plugin is moved aside and replaced, a locked file waits, and unchanged or read-only files are handled correctly.
- **Removing Mods:** Taking out all mods works through every file, even when one of them is locked.
- **Check for Updates:** Fixed releases with only a `Nyxara.zip`, such as v1.0.0 and v1.0.1, not being found. When GitHub has been asked too often, Nyxara reads the releases page instead.
- **Database Is Locked:** Fixed *database is locked* when two requests to read the game started at the same moment. The lists can be used while Nyxara reads.
- **Broken Vehicle Textures:** Fixed light grey sheets on windscreens, solid olive glass over lamps, the lid on boats, and grilles without holes.
- **Low-Detail Models:** Fixed ammunition, weapons, vehicles, props, and buildings showing the blocky shape made to be seen from far away.
- **Wrong Materials & Colours:** Fixed cartridges, grips, and other parts showing the picture of another part, and hats, dungarees, nets, jewellery, cats, cows, goats, horses, and many fish appearing in green, blue, and orange.
- **Characters:** Fixed clothes poking through each other, skin showing through shirts and in the whites of the eyes, watches lying between the feet, heads turning red, and all hair appearing brown.
- **Poses:** Fixed sitting, lying, and falling, because the movement of the skeleton's root was left out.
- **Leaves & Feathers:** Fixed dark and bright green points around leaves, feathers, and other things with holes.
- **Dogs & Cats:** Fixed dogs and cats opening as an empty view, and character files opening as an empty floor tile.
- **Doubled Shapes:** Fixed some props, such as a floor lamp and a doughnut, having every shape twice.
- **Texture List & Tools:** Fixed missing pictures in the list of textures and in *Tools*, sounds not playing in *Tools*, and textures showing a size of 0 bytes.
- **Show in Explorer:** Fixed *Open the folder of that archive again* appearing for files in an archive inside another archive.
- **Lists:** Fixed files and texts of deleted archives, and copies that a mod brought into the game folder, still being listed.
- **Browse Downloads:** Fixed Browse downloading VISE, VODKA, ViceHook, or Kerosene instead of the mod itself. When Nyxara is not sure, it asks.
- **ViceHook & VISE:** Fixed ViceHook being removed from the mods folder when VISE is installed, and loaders being replaced by a copy that does not state its version.
- **Starting Nyxara:** Fixed the folder page opening after the disclaimer at every start, the first page being cut off at the bottom, and settings being overwritten when they could not be read for a moment.
- **Deployment Preview:** Fixed the preview failing on files that wait for a launcher, lose to another mod, or have their place taken.
- **Patch Files:** Fixed `.patch.json` files not working when placed beside the file they change.
- **Paint List:** Fixed the vehicle paints in the Game Catalog Exporter being too dark.
- **Languages:** Fixed the Tools page going back to English, and wrong word forms with numbers in Spanish and Russian.
### Improved
- **Speed & Size:** `Nyxara.exe` is 46 MB instead of 146 MB and no longer unpacks itself at every start, so it opens faster. Lists with tens of thousands of rows scroll smoothly.
- **Models:** All four UV sets and the vertex colours are read, and each part's material comes from its vertices.
- **Exports:** Exported weapons and clothes carry their colour, roughness, metal, and transparency textures. *Export* saves a whole weapon, put together and as worn as it is shown. The relief of saved models is the right way round in Blender.
- **Search:** Searching goes through the whole game when no archive is open, `a|b` finds either word, and a file is found with or without its ending.
- **Editing:** *Edit* gives a file in another form only if Nyxara can put that form back into the game's file.
- **Sounds:** Sounds that the game keeps without compression can be replaced with `.opus` files too.
- **Error Messages:** Windows permission errors are explained in plain words, with the name of the file. A page that fails shows a message with *Open it again*.
- **Archives:** `.rar` files open without WinRAR or 7-Zip.
### Changed
- Updated the application version to **v1.0.2**.
- Rebuilt Nyxara with Rust, Tauri, React, and Tailwind CSS. It looks and works as before, and uses the same mods, profiles, and settings.
- The pages are shown by Microsoft Edge WebView2, which Windows 11 and an updated Windows 10 already have. If it is missing, Nyxara offers Microsoft's page for it.
- Mods are kept in a folder of their own, `%LOCALAPPDATA%\Nyxara`, with `mods`, `scripts`, and `plugins`. What is installed moves there by itself at the first start, with changed settings.
- VODKA and larp are told about that folder. VIctory, darner, and VISE get links to the files, which take no extra room.
- Nyxara no longer writes into the game folder. A mod's file that is named like one of the game's own is left out, and the mod's card names it. Files that an earlier version put there are taken out at the next deploy.
- Wrote `nyxara_mods.dll`, the loader for changed archives, anew. It leaves the first instructions of the game untouched, and Nyxara replaces the older one by itself while the game is not running.
- Wrote the archive engine anew. Archives saved by Nyxara have their table of contents encrypted like the game's own.
- Removed the separate `nyxara_engine.exe`. `Nyxara.exe` runs the engine itself, so Task Manager may show a second `Nyxara.exe`.
- *Settings > Updates* can open the releases on GitHub.
- XML files saved by very early versions, without `block` in their first line, have to be saved from the game once more.
- Put the licences of all libraries into one list. No part of Nyxara is under the LGPL any more.
- Moved the documents into `docs`.
- Removed the `adapters` folder, whose list Nyxara never read.
- The page's pictures, icons and fonts are in `assets` now. There is no `public` folder any more.
### Known Limits & Unfinished Work
- **Not Shown Yet:** Seams, the relief of single threads in fabrics, hair on arms, chest, and legs, expressions of faces, and the place around a cutscene.
- **Bulk Export:** Tested with made-up game files only, not yet with a full copy of the game.
- **Shaders:** Shaders can be read as bytes, not as code.
---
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
