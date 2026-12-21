//! Reads save files and says how many events each has and how long reading took:
//!
//!     cargo run --release -p palcalc-gvas --example walk -- <file.sav>...
//!
//! `--check-sizes` also checks each property's stored size; `--pals` reads only what Pals
//! need (the character data), jumping over the rest.

use std::time::Instant;

use palcalc_gvas::{Event, Handler, Options};

#[derive(Default)]
struct Count {
    events: u64,
    only_characters: bool,
}

impl Handler for Count {
    fn wants(&self, path: &str) -> bool {
        !self.only_characters
            || ".worldSaveData.CharacterSaveParameterMap".starts_with(path)
            || path.starts_with(".worldSaveData.CharacterSaveParameterMap")
    }

    fn event(&mut self, _path: &str, _event: &Event<'_>) {
        self.events += 1;
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = Options {
        check_sizes: args.iter().any(|a| a == "--check-sizes"),
    };
    let only_characters = args.iter().any(|a| a == "--pals");
    for path in args.iter().filter(|a| !a.starts_with("--")) {
        let data = match palcalc_save::read_save_file(path.as_ref()) {
            Ok(data) => data,
            Err(e) => {
                println!("{path}: not unpacked: {e}");
                continue;
            }
        };
        let mut count = Count {
            only_characters,
            ..Count::default()
        };
        let start = Instant::now();
        let result = palcalc_gvas::read_with(&data, &mut count, options);
        let took = start.elapsed();
        match result {
            Ok(_) => println!(
                "{path}: {} events, {:.1} ms ({} MB)",
                count.events,
                took.as_secs_f64() * 1000.0,
                data.len() / 1_000_000
            ),
            Err(e) => println!("{path}: error: {e}"),
        }
    }
}
