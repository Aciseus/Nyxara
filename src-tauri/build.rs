//! Beside what Tauri needs: the page may call exactly the commands that `src/lib/commands.ts` names, and nothing else may.

use std::fs;

fn main() {
    const LIST: &str = "../src/lib/commands.ts";
    println!("cargo:rerun-if-changed={LIST}");
    let list = fs::read_to_string(LIST).expect("src/lib/commands.ts");
    let names = list.lines().filter_map(|line| line.strip_prefix("  ")?.split_once(": [")).map(|(name, _)| name);
    let all: String = ["listen", "complain"].into_iter().chain(names).map(|name| format!("    \"{name}\",\n")).collect();
    let text = format!("# Made by build.rs from src/lib/commands.ts.\n[[permission]]\nidentifier = \"page\"\ndescription = \"Everything that Nyxara's own page asks for\"\ncommands.allow = [\n{all}]\n");
    if fs::read_to_string("permissions/page.toml").ok().as_deref() != Some(&text) {
        fs::create_dir_all("permissions").and_then(|_| fs::write("permissions/page.toml", text)).expect("permissions/page.toml");
    }
    tauri_build::build();
}
