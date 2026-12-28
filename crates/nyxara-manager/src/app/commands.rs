//! Every command that a page may call, in one list: `App::call` is made of it here, and the window makes its Tauri commands of it.

use nyxara_core::error::{bail, Context, Result};
use nyxara_manager::app::App;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
use std::sync::Arc;

/// Hands the whole list to the macro `$then`. The names are those of `src/lib/commands.ts`.
#[macro_export]
macro_rules! every_command {
    ($then:ident) => {
        $then! {
            accept_file(number: u64, yes: bool);
            backup_now();
            by_hand();
            cache_size();
            check_game();
            check_mod(mid: String);
            check_mods();
            check_release();
            choose(number: u64, choice: Vec<String>);
            choose_downloads();
            choose_game();
            choose_runner();
            choose_saves();
            clean_game();
            clear_cache();
            clear_log(which: String);
            combine(key: String, on: bool);
            computer();
            conflict(key: String);
            copy(text: String);
            delete_backup(digest: String);
            delete_profile(name: String);
            deploy();
            diagnose();
            edit_config(mid: String, rel: String);
            film_end(number: u64, name: String, keep: Option<bool>);
            film_part(number: u64, data: String);
            film_start();
            find_broken(answer: String);
            find_page(mid: String, text: String);
            fix(what: String);
            folders();
            get(key: String, number: Option<usize>);
            go_back(mid: String);
            hand_do(key: String, what: String);
            inspect(path: String, choice: Option<Vec<String>>);
            inspect_folder(path: String);
            install_file(path: String, skip: Option<Vec<String>>, choice: Option<Vec<String>>);
            install_release(version: Option<String>);
            interior_save(id: u64, sets: Option<Vec<[u64; 2]>>);
            launch(clean: bool, anyway: Option<bool>);
            link_page(mid: String, key: String);
            look_up(key: String, repo: Option<String>);
            make_mod(name: String, with_files: bool);
            mark_good(mid: String, on: bool);
            move_library();
            new_profile(name: String, source: Option<String>);
            open_folder(which: String);
            open_link(address: String);
            open_mod(mid: String);
            open_notices();
            open_page(mid: String);
            open_profile();
            open_site(key: String, name: Option<String>);
            pick_files();
            pick_folder(title: Option<String>);
            picture(key: String, number: usize);
            pin_mod(mid: String, on: bool);
            place(mid: String);
            profile_picture(name: String, remove: Option<bool>);
            read_code(code: String);
            record_game();
            refresh_shop();
            releases();
            remove_mods(ids: Vec<String>);
            rename_profile(name: String, new: String);
            report();
            restore_backup(digest: String);
            restore_mods(entries: Vec<$crate::app::Switch>);
            rpf_banks(paths: Vec<String>);
            rpf_bytes(path: String, start: Option<u64>);
            rpf_changes();
            rpf_compare(place: String);
            rpf_csv(which: String);
            rpf_drop(place: Option<String>);
            rpf_edit(path: String);
            rpf_export(path: String, original: Option<bool>, worn: Option<f64>);
            rpf_first(which: String);
            rpf_folder(archive: String, inside: String, words: Option<String>, start: Option<usize>);
            rpf_info();
            rpf_install(name: String);
            rpf_list(key: String, words: Option<String>, group: Option<String>, count: Option<usize>);
            rpf_mining(which: String);
            rpf_open_change(place: String);
            rpf_parts(path: String);
            rpf_read(again: Option<bool>, first: Option<String>);
            rpf_related(path: String);
            rpf_remove(name: String);
            rpf_replace(path: String);
            rpf_save_sound(path: String, places: Vec<u64>, kind: Option<String>);
            rpf_save_texture(number: String, name: String, kind: Option<String>);
            rpf_save_textures(path: String, kind: Option<String>);
            rpf_save_weapon(path: String, worn: Option<f64>, parts: Vec<$crate::app::Fitted>, only: Option<bool>);
            rpf_save_obj(path: String, worn: Option<f64>, parts: Option<Vec<$crate::app::Fitted>>, only: Option<bool>);
            rpf_sounds(path: String);
            rpf_stop();
            rpf_texts(words: Option<String>, language: Option<String>, count: Option<usize>);
            rpf_tree();
            rpf_view(path: String);
            rpf_weapon(path: String, read: Option<bool>);
            rpf_words(path: String);
            save_folders(game: String, mods: String, launcher: String, vise: Option<String>);
            save_picks(key: String, picked: Option<Vec<u8>>);
            save_picture(name: String, data: String);
            save_profile(name: String);
            search_folders();
            set_category(mid: String, category: String);
            set_mods(entries: Vec<$crate::app::Switch>);
            set_options(changes: serde_json::Map<String, serde_json::Value>);
            share_mod(mid: String);
            share_profile(name: String);
            show_saved(path: String);
            sort_mods();
            stage_clips(path: String);
            stage_clothes();
            stage_colours(path: String);
            stage_people();
            stage_save(kind: String, id: String, look: Option<u64>, clip: Option<Vec<String>>, hair: Option<String>);
            stage_scenes();
            start();
            stop_game();
            stop_job(number: u64);
            sync_edits();
            tags(path: String, kind: String);
            tool_build_compare(old: String, new: Option<String>);
            tool_build_drop(name: String);
            tool_build_save(name: String);
            tool_builds();
            tool_catalog(kinds: Vec<String>, form: Option<String>);
            tool_collect(what: String);
            tool_collect_stop();
            tool_find(words: Option<String>);
            tool_inspect(path: String);
            tool_map_export(path: String, only: Option<Vec<usize>>);
            tool_map_files(words: Option<String>);
            tool_map_save(path: String, changes: Vec<$crate::app::Moved>);
            tool_models(words: Option<String>);
            tool_native(native: String);
            tool_natives(words: Option<String>);
            tool_pack_check(folder: Option<String>);
            tool_pack_install(folder: String, name: String);
            tool_pack_zip(folder: String, name: String);
            tool_save_script(path: String);
            tool_script(path: String, whole: Option<bool>);
            tool_scripts(words: Option<String>);
            tool_texture(path: String);
            tool_texture_replace(path: String);
            tool_textures(words: Option<String>);
            tool_things(path: String);
            tool_words();
            tool_words_find(with_list: Option<bool>);
            undelete_profile();
            undo_deploy();
            update_mod(mid: String, number: Option<usize>);
            use_code(code: String);
            use_profile(name: String);
            usual_options();
            window(what: String, more: Option<serde_json::Value>);
            world_find(words: String);
            world_interiors();
            world_part(model: usize, name: u32, file: usize);
            world_places(model: u32);
        }
    };
}

/// An argument by its name. One that is left out is the same as `null`.
fn argument<T: DeserializeOwned>(all: &Map<String, Value>, name: &str) -> Result<T> {
    serde_json::from_value(all.get(name).cloned().unwrap_or_default()).with_context(|| format!("The argument '{name}' does not fit."))
}

macro_rules! by_name {
    ($($name:ident($($arg:ident: $kind:ty),*);)*) => {
        pub const NAMES: &[&str] = &[$(stringify!($name)),*];

        impl App {
            /// Run a command by its name.
            #[allow(unused_variables)]
            pub fn call(self: &Arc<Self>, name: &str, all: &Map<String, Value>) -> Result<Value> {
                match name {
                    $(stringify!($name) => {
                        $(let $arg: $kind = argument(all, stringify!($arg))?;)*
                        Ok(serde_json::to_value(self.$name($($arg),*)?)?)
                    })*
                    _ => bail!("There is no command called {name}."),
                }
            }
        }
    };
}

every_command!(by_name);

#[cfg(test)]
mod tests {
    use nyxara_manager::app::commands::*;

    #[test]
    fn the_page_knows_the_same_commands() {
        let page = include_str!("../../../../src/lib/commands.ts");
        let theirs: Vec<&str> = pattern!(r"(?m)^  (\w+): \[").captures_iter(page).map(|found| found.get(1).unwrap().as_str()).collect();
        assert_eq!(theirs, NAMES);
    }
}
