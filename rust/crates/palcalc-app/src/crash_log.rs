//! Help > Export Crash Log: a ZIP to attach to a bug report (C# `CrashSupport`).
//!
//! It holds everything in `data/` (settings, Target Pals, presets, saved paths, and the
//! log files) and the last two saves loaded this session ([`RecentSaves`]). A save's whole
//! folder goes in when it is small (up to 1000 files and 30 MB), except `backup/`;
//! otherwise only its main files: `Level.sav`, `LevelMeta.sav`, `LocalData.sav`,
//! `WorldOption.sav` (each with any split parts), and `Players/*.sav`. Files that can't
//! be read are left out, as the original does.
//!
//! Differences: the original also names player files `Players/<name>.sav.sav` (here
//! `Players/<name>.sav`), leaves out Dimensional Pal Storage files (here they're in
//! `Players/` with the rest), and adds its save cache, which Rusty PalCalc doesn't have.
//! It also builds `CRASHLOG.zip` by itself after a crash; Rusty PalCalc writes nothing
//! outside `data/`, so the crash box has an Export Crash Log button instead.

use std::fs::File;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use zip::write::SimpleFileOptions;

/// The file name the save dialog suggests.
pub const DEFAULT_FILE_NAME: &str = "CRASHLOG.zip";

/// The message when the ZIP couldn't be made (C# `LC_CRASHLOG_FAILED`).
pub const FAILED: &str = "Could not create the crashlog file.";

/// How many recent saves go in (C# `MAX_HISTORY_LENGTH`).
pub const MAX_RECENT_SAVES: usize = 2;

/// A folder this size or bigger goes in by its main files only (C# `IsSmallDirectory`).
const SMALL_FOLDER_FILES: usize = 1000;
const SMALL_FOLDER_BYTES: u64 = 30 * 1000 * 1000;

/// The world folders loaded this session, oldest first, at most [`MAX_RECENT_SAVES`]
/// (C# `CrashSupport.ReferencedSave`). Not saved.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecentSaves(Vec<PathBuf>);

impl RecentSaves {
    /// Notes a loaded save. Loading the same one again doesn't add it twice in a row.
    pub fn note(&mut self, world_folder: &Path) {
        if self.0.last().map(PathBuf::as_path) != Some(world_folder) {
            self.0.push(world_folder.to_path_buf());
        }
        while self.0.len() > MAX_RECENT_SAVES {
            self.0.remove(0);
        }
    }

    pub fn folders(&self) -> &[PathBuf] {
        &self.0
    }
}

/// One file to put in the ZIP: its name there (with `/`) and where it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
}

/// What goes in the ZIP, in order: the data folder, then each recent save as
/// `save-<n>/…`. `skip` is the ZIP being written, left out if it's in one of them.
pub fn entries(data_folder: &Path, saves: &[PathBuf], skip: &Path) -> Vec<Entry> {
    let mut out: Vec<Entry> = files_under(data_folder)
        .into_iter()
        .map(|(name, path)| Entry { name, path })
        .collect();
    for (i, save) in saves.iter().enumerate() {
        let prefix = format!("save-{i}");
        if is_small_folder(save) {
            for (rel, path) in files_under(save) {
                if !rel.contains("backup/") {
                    out.push(Entry {
                        name: format!("{prefix}/{rel}"),
                        path,
                    });
                }
            }
        } else {
            for base in ["Level", "LevelMeta", "LocalData", "WorldOption"] {
                let parts = palcalc_savegame::save_file_parts(save, &format!("{base}.sav"));
                let single = parts.len() == 1;
                for (n, path) in parts.into_iter().enumerate() {
                    let name = if single {
                        format!("{prefix}/{base}.sav")
                    } else {
                        format!("{prefix}/{base}-{n}.sav")
                    };
                    out.push(Entry { name, path });
                }
            }
            let mut players: Vec<PathBuf> = std::fs::read_dir(save.join("Players"))
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "sav"))
                .collect();
            players.sort();
            for path in players {
                let file = path.file_name().unwrap_or_default().to_string_lossy();
                out.push(Entry {
                    name: format!("{prefix}/Players/{file}"),
                    path,
                });
            }
        }
    }
    let skip = std::fs::canonicalize(skip).unwrap_or_else(|_| skip.to_path_buf());
    out.retain(|e| std::fs::canonicalize(&e.path).map_or(true, |p| p != skip));
    out
}

/// Writes the ZIP to `out` (replacing it), compressed. A file that can't be read is left
/// out; a ZIP that can't be written is an error, and nothing half-written is left.
pub fn write_zip(out: &Path, entries: &[Entry]) -> io::Result<()> {
    let result = (|| {
        let mut zip = zip::ZipWriter::new(File::create(out)?);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for entry in entries {
            let Ok(mut file) = File::open(&entry.path) else {
                continue;
            };
            zip.start_file(entry.name.as_str(), options)
                .map_err(io::Error::other)?;
            io::copy(&mut file, &mut zip)?;
        }
        zip.finish().map_err(io::Error::other)?.flush()
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(out);
    }
    result
}

/// Every file under `folder`, as (`a/b.txt` relative name, path), sorted by name.
fn files_under(folder: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(t) if t.is_dir() => stack.push(path),
                Ok(t) if t.is_file() => {
                    if let Ok(rel) = path.strip_prefix(folder) {
                        let name = rel
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("/");
                        found.push((name, path));
                    }
                }
                _ => {}
            }
        }
    }
    found.sort();
    found
}

/// Up to 1000 files and 30 MB in all (C# `IsSmallDirectory`).
fn is_small_folder(folder: &Path) -> bool {
    let (mut count, mut bytes) = (0usize, 0u64);
    for (_, path) in files_under(folder) {
        if let Ok(meta) = std::fs::metadata(&path) {
            count += 1;
            bytes += meta.len();
        }
        if count > SMALL_FOLDER_FILES || bytes > SMALL_FOLDER_BYTES {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("palcalc-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn put(path: &Path, bytes: usize) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, vec![b'x'; bytes]).unwrap();
    }

    fn names(entries: &[Entry]) -> Vec<&str> {
        entries.iter().map(|e| e.name.as_str()).collect()
    }

    #[test]
    fn recent_saves_keep_the_last_two() {
        let mut recent = RecentSaves::default();
        for f in ["/a", "/a", "/b", "/c"] {
            recent.note(Path::new(f));
        }
        assert_eq!(recent.folders(), [PathBuf::from("/b"), PathBuf::from("/c")]);
    }

    #[test]
    fn a_small_save_goes_in_whole_without_backups() {
        let root = scratch("small");
        let (data, save) = (root.join("data"), root.join("world"));
        put(&data.join("settings.json"), 10);
        put(&data.join("log.txt"), 10);
        put(&save.join("Level.sav"), 10);
        put(&save.join("Players/0001.sav"), 10);
        put(&save.join("backup/world/Level.sav"), 10);
        let out = data.join(DEFAULT_FILE_NAME);
        put(&out, 1);
        let list = entries(&data, std::slice::from_ref(&save), &out);
        assert_eq!(
            names(&list),
            [
                "log.txt",
                "settings.json",
                "save-0/Level.sav",
                "save-0/Players/0001.sav"
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_large_save_goes_in_by_its_main_files() {
        let root = scratch("large");
        let save = root.join("world");
        put(&save.join("Level_0.sav"), 10);
        put(&save.join("Level_1.sav"), 10);
        put(&save.join("LevelMeta.sav"), 10);
        put(&save.join("Players/0001.sav"), 10);
        put(&save.join("Players/0001_dps.sav"), 10);
        put(&save.join("big.bin"), 31 * 1000 * 1000);
        let list = entries(
            &root.join("no-data"),
            std::slice::from_ref(&save),
            &root.join("x.zip"),
        );
        assert_eq!(
            names(&list),
            [
                "save-0/Level-0.sav",
                "save-0/Level-1.sav",
                "save-0/LevelMeta.sav",
                "save-0/Players/0001.sav",
                "save-0/Players/0001_dps.sav",
            ]
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_zip_holds_the_files() {
        let root = scratch("zip");
        put(&root.join("data/settings.json"), 100);
        std::fs::write(root.join("data/log.txt"), "hello").unwrap();
        let out = root.join("out.zip");
        let list = entries(&root.join("data"), &[], &out);
        write_zip(&out, &list).unwrap();
        let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        assert_eq!(zip.len(), 2);
        let mut text = String::new();
        io::Read::read_to_string(&mut zip.by_name("log.txt").unwrap(), &mut text).unwrap();
        assert_eq!(text, "hello");

        // A folder that isn't there: an error, and no file left behind.
        let missing = root.join("missing/out.zip");
        assert!(write_zip(&missing, &list).is_err());
        assert!(!missing.exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
