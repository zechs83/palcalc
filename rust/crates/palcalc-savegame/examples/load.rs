//! Loads world folders (the folders with `Level.sav`) and prints what was found and how long
//! it took:
//!
//! ```text
//! cargo run --release -p palcalc-savegame --example load -- <world folder>...
//! ```

use std::time::Instant;

fn main() {
    let db = palcalc_data::GameData::embedded();
    let folders: Vec<String> = std::env::args().skip(1).collect();
    if folders.is_empty() {
        eprintln!("usage: load <world folder>...");
        std::process::exit(2);
    }
    for folder in folders {
        let start = Instant::now();
        match palcalc_savegame::load_world(folder.as_ref(), db) {
            Ok(w) => {
                let c = &w.contents;
                println!(
                    "{folder}: \"{}\", {} Pals, {} players, {} guilds, {} bases, {} containers, {} warnings, {:.0} ms",
                    w.world_name,
                    c.pals.len(),
                    c.players.len(),
                    c.guilds.len(),
                    c.bases.len(),
                    c.containers.len(),
                    w.warnings.len(),
                    start.elapsed().as_secs_f64() * 1000.0
                );
            }
            Err(e) => println!("{folder}: failed: {e}"),
        }
    }
}
