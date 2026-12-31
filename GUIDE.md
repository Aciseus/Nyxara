# Nyxara guide

## What each section does

- **Mods**: library, load order, categories, trust scan and config editing.
- **Profiles**: separate setups, modpack import/export and optional separate save games.
- **Conflicts**: shows files changed by several mods and can combine edits to `.xml`,
  `.meta`, `.ini` and `.cfg` files. Comments in those files are not kept.
- **Game**: clean-game record, saved copies of your own game `.exe`, and detected loaders.
- **Browse**: one list of GTA 6 mods with the name, pictures and description from each mod's own
  page. A mod found on several sites is listed once. *Install* downloads GitHub-hosted mods inside
  Nyxara and checks them against GitHub's checksum. Files that are stored on a mod site come through
  Nyxara's built-in browser. If the site wants something first, its page opens in a window; if it cannot
  be reached that way, your own browser gets the file and Nyxara installs it when it arrives. *Updates* shows new versions with their release notes.
  Updating keeps your edited config files, and *Go back* returns to the previous version.
- **RPF Manager**: explore every file of the game, loose or in an archive, look at models in 3D, search every text, export files,
  and make or install mods that change them.
- **Crash help**: game logs, Windows error reports and the last mod mentioned before a crash.
- **Settings**: folders, deploy method, launch options and safety.

## Starting the game

`game_scarlett_master.exe` is a program for the Xbox, so Windows cannot start it by itself. Nyxara starts the program that
runs it: Foxhound, VIctory, darner, larp, VODKA, or another one with your own arguments (`{game}` stands for the game file).
*Launch without any mods* renames the mods folder to `mods (off)` and takes the links out while you play, and changes both back afterwards. If Nyxara was
closed in the meantime, it does that at its next start.

You can install mods while the game runs; it uses them the next time it starts. If Nyxara itself started the game, they wait:
close the game and press *Deploy*. Do the same when a card says *Waits for the game*, which means that one of the files is locked.

Mods can be installed, sorted and switched on before you choose a game folder. Deploying and
launching need the folder that contains `game_scarlett_master.exe`. No other name is accepted.

## Where mods go

A mod is switched on and placed as soon as it is installed. You can turn that off in Settings. Nyxara asks first
when the safety check finds something, and waits when a required mod or the game folder is missing.

| Kind of mod | Folder in `%LOCALAPPDATA%\Nyxara` |
| --- | --- |
| Plugin (`.asi`), also for ViceHook | `mods` |
| Lua mod for ViceHook | `mods\scripts\<mod>` |
| Changed archives (`.rpf`) | `mods\rpf` |
| Plugin for VISE or ScriptHook-VI | `plugins` |
| Luau script (`.luau`) | `scripts` |
| Single models and textures, with VISE | `mods\stream` |
| Data files, with VISE | `mods\common`, `mods\platform`, `mods\update` |

Mods are neither in your launcher's folder nor in the game folder. Nyxara lets each program that runs the game find them:

- **VODKA** has a setting for one more mods folder. Nyxara writes it to `launcher-config.json`, once, while VODKA's launcher is closed.
- **larp** is told the folder when Nyxara starts it.
- **VIctory, darner and VISE** read only the folders beside themselves. Nyxara puts links to your mods there: the same file under a
  second name, which takes no room. On a drive without links it puts copies there. They go when the mod goes, and a file of yours
  that had the same name comes back. VODKA gets links too as long as its launcher is open.

Your mods from an earlier version move by themselves the first time, with their changed settings. Files in your launcher's `mods` folder that Nyxara
does not know stay there and go on working. You can choose another mods folder in Settings.

Mods made of a `dxgi.dll` or a similar file only work beside the program that runs the game, so they go there; choose that program under *Runner folder*. Without a
launcher, mods wait and their card says *Needs your launcher*. After installing, Nyxara reads every file back and
checks that what loads it is there. *Ready in game* means both are right; it does not mean that the mod has no bugs. The table above
shows where each kind goes. A file that has the name of one of the game's own files (other than an archive, which goes to
`mods\rpf`) would change the game folder, so it is left out, and the mod's card names it; the rest of the mod is placed.

Nyxara also watches both folders. Plugins, scripts and archives that you add by hand are checked (64-bit plugin,
not cut short, made for GTA VI, right folder) and listed on the Mods page, where you can take them over, take them
out of the game, or leave them alone. Use *Record clean game* on the Game page first: without that record, a
hand-added `.dll` or `.rpf` in the game folder cannot be told from the game's own.

## RPF Manager

RPF Manager is built into Nyxara. It reads the keys from your own game file each time and stores none. Changed archives are
new files in the mods folder; the game's archives are never written to. They only work with a loader, `nyxara_mods.dll`,
which Nyxara puts in place first. Models can be looked at
in 3D and exported for a 3D program.

Nyxara starts reading when you open RPF Manager: every file and every text of your game once. The list is kept in Nyxara's data
folder (`game_index.db`) and only read again where the game changed. *Stop* ends it; what was read so far is kept. The lists can be used
while it reads. The map is put
together from that list afterwards.

- **Map**: click a part for its name, model and place. *Find model* opens it in the file list, *Save texture* and *Save raw* write it
  to a folder of your choice. Its layers show grass, roads and paths, and the insides of buildings, too.
- **Audio**: click a sound to hear it, or save one or all of a bank.
- **Open** on a drawable: the model large, with textures, materials and bytes. The camera saves a picture, the film button records
  an `.mp4` (VP9 video; if your player does not show it, VLC does).

Everything shown in 3D comes from your own game files, in its most detailed version. A file that is the version seen from far away
opens with the full model; saving, editing and replacing still use the file you chose. Files of your mods are not in these lists.
*Preview quality* in Settings says how large textures are in the 3D view: up to 512 pixels, up to 1024, or with *High* their full size.
A model with very many large textures gets smaller ones, so that they fit on your graphics card.

Characters are shown dressed, with their hair, beards and accessories, and animals with their fur. **Animations** plays a clip on what
it was made for: a person, the animal, the object itself, or the light of a sign. **Cutscenes** plays a scene with everybody and everything in it, one
section after the other, through the scene's own cameras. Drag to look around yourself; *Scene camera* goes back. Whoever or whatever
the game's files name no model for is left out and listed under *Not shown*. Expressions of faces and the place around a scene are not
shown yet.

**Interiors** lists the insides of buildings with their rooms, and with what the game can put in them. *Save as glTF* writes one with
everything that stands in it and with what you ticked, as one model for other 3D programs.

Shaders can be listed and read as bytes; Nyxara cannot turn them back into code yet.

**Your mod** lists what you edited or replaced. *Compare* shows a file beside the one of your game: models side by side, turning
together; pictures side by side or on top of each other; texts with every changed line; sounds one after the other.

**Put together**, beside a weapon in the 3D view, chooses the part in each slot. *Read the presets* also lists the game's own sets of
parts. *Save this weapon* writes it to a `.glb` with the parts you see.

*Export* saves a model as glTF. *Save as OBJ* is for programs that do not open that; OBJ has no bones and no movements. When a character
is saved, *Hair in the saved file* chooses how the hair is made: ribbons as Nyxara shows them, cards (flat strips with a picture), or only
the hair, as lines or as Alembic.

Normal maps in saved models are turned the way that Blender and glTF count (green points up). Textures that you save by themselves stay
as the game has them (green points down), so that they can go back into it.

Every list is in alphabetical order, with numbers counted as numbers (`aim_2` before `aim_10`). A file that a mod in the game folder
carries a second copy of is listed once, from the game's own archive. A weapon is shown put together from its parts, as the game
first shows it. *As new*, *Used* and *Worn* above it choose how worn and dirty it is, and *Export* saves it that way.

**Tools** holds twelve tools:

- **Game Catalog Exporter**: vehicles, weapons, characters, clothes, vehicle parts, paints and shop files as CSV files or one JSON file.
- **Build Comparison**: *Keep this build* stores the game's files, its English text and the natives its scripts call (`builds` in
  Nyxara's data folder, about 300 MB). After a game update, compare a kept build with the game as it is now: files, scripts, natives
  and text added, removed and changed.
- **Native Reference Finder**: every native the scripts call, and every script that calls one. Names come from a mod loader's
  `natives.<build>.json` when there is one (VISE has it); otherwise natives are shown by their address.
- **Script Explorer**: a script as its listing and as pseudocode that can be read (not compiled again), and the natives it calls.
- **3D Asset Viewer**: any model by name: vehicles, weapons, characters, props.
- **Texture Toolkit**: find a texture by name or number, see it with its size and form, its red, green, blue and alpha alone and
  its smaller levels, save it as PNG or DDS, or replace it with a
  picture of your own (brought to the texture's size; it goes into *Your mod*).
- **Audio Toolkit**: sound banks: listen, and save one sound, the chosen ones or all as WAV.
- **Resource Inspector**: a file's kind, sizes, resource header and first bytes; PSO, RBF0 and PSIN data as XML.
- **Map Editor**: the things a map file (`.zmap`) places, with their place, heading and scale. Move, turn or resize one, give it
  another model, add a copy or hide it; the changes go into *Your mod*. A thing cannot be taken out of a map file, so a hidden one
  is moved far under the map, and a thing that carries data of its own (lights, doors) cannot be copied yet. *Save as glTF* writes the
  things with their models in their places.
- **Mod Packaging**: choose a folder of loose files laid out like the game. Nyxara checks it, lists the archives and nested archives
  that will be built again (only those that files go into), then installs it or saves it as a `.zip`.
- **Bulk Export**: everything of one sort at once, with a list of it: films, game data as JSON, tables as XML, the list of textures,
  height maps, walking maps, and how all vehicles, weapons and clothes are made. *World data* has roads, pavements, railways, water, lamps
  and zones; *Lists* has tattoos, shops, number plates and liveries; *Sound data* has sounds, voices and the radio; *Dialogue* has
  who says which line. *Weather and light* has every weather at each hour; *Model list* has the size and range of every model;
  *Breakable things* and *Cloth* have what each thing weighs, breaks at and hangs on. *Fonts*, *Subtitles* and *Texture users* are there
  too. The films take many gigabytes.
- **Name Finder**: looks through your game for the names behind the numbers in its files. Nyxara does this by itself once after it has read
  your game; a list from somebody else can be added.

## Mod sites

Nyxara only reads what each site allows in its `robots.txt`, with at most four requests at a time,
and keeps the answers on disk. It starts when the program starts, so Browse is ready when you open it.

| Site | What Nyxara can do |
| --- | --- |
| GTA6-Mods.io | Lists every mod and reads each mod's page. When you press *Install*, Nyxara's built-in browser gets that one file, as your own browser would. Nothing is downloaded by itself. Mods stored on GitHub come from there. |
| GTA6-Mods.fr | Listed if the site lets apps read its list, otherwise linked below the mods. |

## Describing a mod

A mod can include a `mod.json`; `mod.schema.json` lists every field. For example:

```json
{"id": "better-traffic", "name": "Better Traffic", "version": "1.2.0", "author": "you",
 "requires": ["core-lib >=2.0"], "github": "you/better-traffic"}
```

## Keeping everything in one folder

Put an empty file named `portable.flag` beside `Nyxara.exe`, or start it with `--portable`. Nyxara then keeps its profiles,
settings, lists and logs in `NyxaraData` beside the program.

## Updating

The version box at the bottom of the sidebar asks github.com/Aciseus/Nyxara/releases for the newest version. If there is one, Nyxara
shows its notes, downloads it, compares it with its checksum and opens again as the new version. *Settings > Updates* can also go back
to an older release, or open the releases on GitHub.
