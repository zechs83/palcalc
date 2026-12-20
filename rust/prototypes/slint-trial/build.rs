//! Compiles the .slint screens and packs every Pal portrait into the program, so the
//! trial is a single file like the real downloads will be.

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("the .slint files compile");

    // The portraits already live in the original WPF project, one <InternalName>.png each.
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let pals = manifest.join("../../../PalCalc.UI/Resources/Pals");
    println!("cargo:rerun-if-changed={}", pals.display());

    let mut files: Vec<PathBuf> = std::fs::read_dir(&pals)
        .expect("PalCalc.UI/Resources/Pals exists")
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    files.sort();

    let mut table = String::from("pub static PORTRAITS: &[(&str, &[u8])] = &[\n");
    for file in &files {
        let name = file.file_stem().unwrap().to_string_lossy();
        let path = file.canonicalize().unwrap();
        writeln!(
            table,
            "    ({name:?}, include_bytes!({:?})),",
            path.display().to_string()
        )
        .unwrap();
    }
    table.push_str("];\n");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("portraits.rs");
    std::fs::write(out, table).unwrap();
}
