//! The log file in `data/` (C# `AppLogging`, which uses Serilog's file sink), written the
//! same way: a line `[HH:mm:ss INF Source] text` per message (local time; an error's
//! details on the lines after), Information and up only. A file that has reached 1 MB is
//! left for a new one, `log_001.txt`, then `log_002.txt`, and so on; only the newest two
//! are kept. Started again, it carries on in the newest file. If the folder can't be
//! written, messages are dropped and the app carries on.
//!
//! Help > Debug Logging ([`set_debug_logging`], off at every start as in the original)
//! adds Debug lines too, from Rusty PalCalc's own code only: the window libraries' debug
//! output would bury them.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

/// Help > Debug Logging. Not saved: every start is off.
static DEBUG_LOGGING: AtomicBool = AtomicBool::new(false);

/// Turns Debug lines in the log on or off (C# `IsDebugLoggingEnabled`).
pub fn set_debug_logging(on: bool) {
    DEBUG_LOGGING.store(on, Ordering::Relaxed);
    log::set_max_level(if on {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    });
}

/// Whether Debug lines are being written.
pub fn debug_logging() -> bool {
    DEBUG_LOGGING.load(Ordering::Relaxed)
}

/// Whether a message's source is Rusty PalCalc's own code (its crates' module paths).
fn is_ours(target: &str) -> bool {
    target.starts_with("palcalc") || target.starts_with("rusty_palcalc")
}

/// The first log file's name.
pub const LOG_FILE_NAME: &str = "log.txt";

/// A file that has reached this size is left for a new one.
pub const MAX_LOG_BYTES: u64 = 1024 * 1024;

/// How many files are kept (the one in use and the one before it).
const KEPT_FILES: usize = 2;

/// How serious a message is (Serilog's levels).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Verbose,
    Debug,
    Information,
    Warning,
    Error,
    Fatal,
}

impl Level {
    /// The three letters in the log.
    pub fn code(self) -> &'static str {
        match self {
            Level::Verbose => "VRB",
            Level::Debug => "DBG",
            Level::Information => "INF",
            Level::Warning => "WRN",
            Level::Error => "ERR",
            Level::Fatal => "FTL",
        }
    }
}

/// One message as it's written: `[time LVL source] text`, a line break, and the error's
/// details (C# writes an exception's `ToString()` there). The text is written as it is,
/// but the details are written line by line, each ending in the system's line break, the
/// way C# reads them (`\r\n`, `\r`, and `\n` all end a line).
pub fn format_message(
    time: &str,
    level: Level,
    source: Option<&str>,
    text: &str,
    error: Option<&str>,
) -> String {
    let mut line = format!(
        "[{time} {} {}] {text}\n",
        level.code(),
        source.unwrap_or("")
    );
    if let Some(e) = error {
        for l in read_lines(e) {
            line.push_str(l);
            line.push_str(crate::dotnet_path::NEW_LINE);
        }
    }
    line
}

/// The lines of `text` like .NET `StringReader.ReadLine`: `\r\n`, `\r`, or `\n` ends a
/// line, and a break at the very end doesn't start another.
fn read_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        match rest.find(['\r', '\n']) {
            Some(at) => {
                lines.push(&rest[..at]);
                let skip = if rest[at..].starts_with("\r\n") { 2 } else { 1 };
                rest = &rest[at + skip..];
            }
            None => {
                lines.push(rest);
                rest = "";
            }
        }
    }
    lines
}

/// A log file being written.
pub struct LogFile {
    folder: PathBuf,
    /// The file in use, its sequence number (`None` for `log.txt`), and its size.
    open: Option<(File, Option<u32>, u64)>,
}

impl LogFile {
    /// Starts logging into `folder` (nothing is opened until the first message).
    pub fn start(folder: &Path) -> LogFile {
        LogFile {
            folder: folder.to_path_buf(),
            open: None,
        }
    }

    /// Writes a message now (Information and up; others are dropped).
    pub fn write(&mut self, level: Level, source: Option<&str>, text: &str, error: Option<&str>) {
        if level < Level::Information {
            return;
        }
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        let message = format_message(&time, level, source, text, error);
        self.write_text(&message);
    }

    /// Writes a message already laid out.
    pub fn write_text(&mut self, message: &str) {
        if self.open.is_none() {
            // The newest file there, or log.txt.
            let sequence = log_files(&self.folder)
                .into_iter()
                .map(|(_, s)| s)
                .max()
                .flatten();
            self.open_file(sequence);
        }
        let full = self
            .open
            .as_ref()
            .is_some_and(|(_, _, size)| *size >= MAX_LOG_BYTES);
        if full {
            let next = self.open.as_ref().and_then(|(_, s, _)| *s).unwrap_or(0) + 1;
            self.open_file(Some(next));
        }
        if let Some((file, _, size)) = &mut self.open
            && file.write_all(message.as_bytes()).is_ok()
        {
            *size += message.len() as u64;
        }
    }

    fn open_file(&mut self, sequence: Option<u32>) {
        let path = self.folder.join(file_name(sequence));
        self.open = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .ok()
            .map(|f| {
                let size = f.metadata().map_or(0, |m| m.len());
                (f, sequence, size)
            });
        if self.open.is_some() {
            self.remove_old(sequence);
        }
    }

    /// Removes all but the newest files, never the one in use. Files with the same number
    /// (`log_007.txt`, `log_0007.txt`) stay in the order the folder lists them, as in
    /// Serilog.
    fn remove_old(&self, current: Option<u32>) {
        let current_name = file_name(current);
        let mut files = log_files(&self.folder);
        if !files.iter().any(|(n, _)| *n == current_name) {
            files.push((current_name.clone(), current));
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.1));
        for (name, _) in files
            .into_iter()
            .filter(|(n, _)| *n != current_name)
            .skip(KEPT_FILES - 1)
        {
            let _ = std::fs::remove_file(self.folder.join(name));
        }
    }
}

fn file_name(sequence: Option<u32>) -> String {
    match sequence {
        None => LOG_FILE_NAME.to_owned(),
        Some(n) => format!("log_{n:03}.txt"),
    }
}

/// The log files in `folder`: `log.txt` (no number) and `log_NNN.txt` (three digits or
/// more). Names are matched exactly, as .NET does on Linux; on Windows Serilog would also
/// count `LOG.TXT` and the like, which the app never writes.
fn log_files(folder: &Path) -> Vec<(String, Option<u32>)> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let middle = name.strip_prefix("log")?.strip_suffix(".txt")?;
            if middle.is_empty() {
                return Some((name, None));
            }
            let digits = middle.strip_prefix('_')?;
            (digits.len() >= 3 && digits.bytes().all(|b| b.is_ascii_digit()))
                .then(|| digits.parse().ok().map(|n| (name.clone(), Some(n))))
                .flatten()
        })
        .collect()
}

/// The app's logger for the `log` crate: each message goes to the log file (its target is
/// the source) and, like C#'s console output, to the terminal.
pub struct AppLogger {
    file: Mutex<LogFile>,
}

impl log::Log for AppLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Info
            || (metadata.level() == log::Level::Debug
                && debug_logging()
                && is_ours(metadata.target()))
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let level = match record.level() {
            log::Level::Error => Level::Error,
            log::Level::Warn => Level::Warning,
            log::Level::Info => Level::Information,
            log::Level::Debug => Level::Debug,
            log::Level::Trace => Level::Verbose,
        };
        let text = record.args().to_string();
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        let message = format_message(&time, level, Some(record.target()), &text, None);
        eprint!("{message}");
        if let Ok(mut file) = self.file.lock() {
            file.write_text(&message);
        }
    }

    fn flush(&self) {}
}

/// Sends the app's messages to `log.txt` in `data_folder` (once; later calls do nothing).
pub fn start_logging(data_folder: &Path) {
    let logger = AppLogger {
        file: Mutex::new(LogFile::start(data_folder)),
    };
    if log::set_logger(Box::leak(Box::new(logger))).is_ok() {
        set_debug_logging(false);
    }
}

/// Where the log is, for messages that point to it.
pub fn log_path(data_folder: &Path) -> PathBuf {
    data_folder.join(LOG_FILE_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Log;

    /// Debug lines are written only with Debug Logging on, and only from our own code.
    #[test]
    fn debug_logging_adds_only_our_debug_lines() {
        let dir = std::env::temp_dir().join(format!("palcalc-debug-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let logger = AppLogger {
            file: Mutex::new(LogFile::start(&dir)),
        };
        let line = |target: &str, level: log::Level, text: &str| {
            logger.log(
                &log::Record::builder()
                    .target(target)
                    .level(level)
                    .args(format_args!("{text}"))
                    .build(),
            );
        };

        set_debug_logging(false);
        line("palcalc_app::saves", log::Level::Debug, "hidden while off");
        line("palcalc_app::saves", log::Level::Info, "always shown");
        set_debug_logging(true);
        line("palcalc_app::saves", log::Level::Debug, "shown while on");
        line("winit::window", log::Level::Debug, "not ours");
        set_debug_logging(false);

        let text = std::fs::read_to_string(dir.join(LOG_FILE_NAME)).unwrap();
        assert!(!text.contains("hidden while off"), "{text}");
        assert!(
            text.contains("INF palcalc_app::saves] always shown"),
            "{text}"
        );
        assert!(
            text.contains("DBG palcalc_app::saves] shown while on"),
            "{text}"
        );
        assert!(!text.contains("not ours"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
