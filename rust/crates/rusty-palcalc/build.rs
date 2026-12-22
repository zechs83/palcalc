//! Compiles the .slint screens with Slint's dark Fluent style, and packs every Pal portrait
//! into the program so it stays a single file. For Windows it also embeds the icon and
//! version details that Explorer shows for the .exe.

use std::fmt::Write as _;
use std::path::PathBuf;

fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent-dark".into());
    slint_build::compile_with_config("ui/main.slint", config).expect("the .slint files compile");

    // The portraits live in the original WPF project, one <InternalName>.png each.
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

    // Checked at run time of build.rs, so a Linux-to-Windows cross build gets it too.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        windows_resources(&manifest);
    }
}

/// Builds `icon.ico` (16 to 256 pixels) from `assets/icon.png` and a resource script with
/// the icon and version, then links them into the .exe.
fn windows_resources(manifest: &std::path::Path) {
    use image::codecs::ico::{IcoEncoder, IcoFrame};
    use image::imageops::FilterType;

    let png = manifest.join("assets/icon.png");
    println!("cargo:rerun-if-changed={}", png.display());
    let icon = image::open(&png)
        .expect("assets/icon.png reads")
        .into_rgba8();
    let frames: Vec<IcoFrame> = [16, 24, 32, 48, 64, 128, 256]
        .into_iter()
        .map(|size| {
            let small = image::imageops::resize(&icon, size, size, FilterType::Lanczos3);
            IcoFrame::as_png(small.as_raw(), size, size, image::ExtendedColorType::Rgba8)
                .expect("an icon size encodes")
        })
        .collect();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ico = out.join("icon.ico");
    let file = std::fs::File::create(&ico).unwrap();
    IcoEncoder::new(file)
        .encode_images(&frames)
        .expect("icon.ico writes");

    // FILEVERSION wants four numbers; "0.1.0-beta" gives 0,1,0,0.
    let version = std::env::var("CARGO_PKG_VERSION").unwrap();
    let number = |i: usize| -> u32 {
        let core = version.split('-').next().unwrap_or("");
        core.split('.')
            .nth(i)
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    };
    let (major, minor, patch) = (number(0), number(1), number(2));
    let rc = format!(
        r#"1 ICON "{ico}"
1 VERSIONINFO
FILEVERSION {major},{minor},{patch},0
PRODUCTVERSION {major},{minor},{patch},0
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "FileDescription", "Rusty PalCalc"
      VALUE "ProductName", "Rusty PalCalc"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "OriginalFilename", "rusty-palcalc.exe"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        ico = ico.display().to_string().replace('\\', "/"),
    );
    let script = out.join("rusty-palcalc.rc");
    std::fs::write(&script, rc).unwrap();
    embed_resource::compile(&script, embed_resource::NONE)
        .manifest_required()
        .expect("the Windows resources compile");
}
