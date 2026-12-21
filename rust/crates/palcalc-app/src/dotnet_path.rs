//! .NET's path rules (`System.IO.Path`, `Directory`, `File`, `List<T>.Sort`), so paths
//! are cleaned, joined, and listed exactly as the C# app does it.
//!
//! On Linux the rules below were measured against .NET 11. On Windows the full path
//! comes from the same system call .NET uses (`GetFullPathNameW`, through
//! `std::path::absolute`).

use std::cmp::Ordering;
use std::path::Path;

/// The separator .NET writes (`Path.DirectorySeparatorChar`).
pub const SEPARATOR: char = if cfg!(windows) { '\\' } else { '/' };

/// The line break .NET writes (`Environment.NewLine`).
pub const NEW_LINE: &str = if cfg!(windows) { "\r\n" } else { "\n" };

/// Whether `c` separates folders (`/` everywhere, `\` too on Windows).
pub fn is_separator(c: char) -> bool {
    c == '/' || (cfg!(windows) && c == '\\')
}

/// How much of `path` is its root (`PathInternal.GetRootLength`): `/` on Linux; on
/// Windows `C:`, `C:\`, `\`, or `\\server\share\`.
pub fn root_length(path: &str) -> usize {
    let b = path.as_bytes();
    if !cfg!(windows) {
        return usize::from(b.first() == Some(&b'/'));
    }
    let sep = |i: usize| b.get(i).is_some_and(|&c| c == b'/' || c == b'\\');
    if sep(0) && sep(1) {
        // \\server\share\ (and \\?\ or \\.\ forms, roughly)
        let mut i = 2;
        for _ in 0..2 {
            while i < b.len() && !sep(i) {
                i += 1;
            }
            if i < b.len() {
                i += 1;
            }
        }
        return i;
    }
    if sep(0) {
        return 1;
    }
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
        return if sep(2) { 3 } else { 2 };
    }
    0
}

/// `Path.IsPathRooted`.
pub fn is_rooted(path: &str) -> bool {
    let b = path.as_bytes();
    if cfg!(windows) {
        b.first().is_some_and(|&c| c == b'/' || c == b'\\')
            || (b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic())
    } else {
        b.first() == Some(&b'/')
    }
}

/// `Path.GetFileName`: after the last separator.
pub fn file_name(path: &str) -> &str {
    let root = root_length(path);
    for (i, c) in path.char_indices().rev() {
        if i < root || is_separator(c) {
            return &path[i + c.len_utf8()..];
        }
    }
    path
}

/// `Path.GetExtension`: from the last `.` of the name, or "" when there is none or it
/// ends the name.
pub fn extension(path: &str) -> &str {
    for (i, c) in path.char_indices().rev() {
        if c == '.' {
            return if i + 1 == path.len() { "" } else { &path[i..] };
        }
        if is_separator(c) {
            break;
        }
    }
    ""
}

/// `Path.GetFileNameWithoutExtension`.
pub fn file_stem(path: &str) -> &str {
    let name = file_name(path);
    name.rfind('.').map_or(name, |i| &name[..i])
}

/// `Path.GetDirectoryName`: the path without its last part (and the separators before
/// it), with repeated separators made single; `None` for a root or an empty path.
pub fn directory_name(path: &str) -> Option<String> {
    if path.is_empty() || (cfg!(windows) && path.chars().all(|c| c == ' ')) {
        return None;
    }
    let chars: Vec<(usize, char)> = path.char_indices().collect();
    let root_bytes = root_length(path);
    let root = chars.iter().take_while(|(i, _)| *i < root_bytes).count();
    let mut end = chars.len();
    if end <= root {
        return None;
    }
    loop {
        if end <= root {
            break;
        }
        end -= 1;
        if is_separator(chars[end].1) {
            break;
        }
    }
    while end > root && is_separator(chars[end - 1].1) {
        end -= 1;
    }
    let byte_end = chars.get(end).map_or(path.len(), |(i, _)| *i);
    Some(normalize_separators(&path[..byte_end]))
}

/// `PathInternal.NormalizeDirectorySeparators`: one separator where there were several
/// (after a Windows `\\server` start), written as [`SEPARATOR`].
fn normalize_separators(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let keep_start = if cfg!(windows) && path.len() >= 2 && path.chars().take(2).all(is_separator) {
        out.push(SEPARATOR);
        out.push(SEPARATOR);
        2
    } else {
        0
    };
    let mut last_was_separator = keep_start > 0;
    for c in path.chars().skip(keep_start) {
        if is_separator(c) {
            if !last_was_separator {
                out.push(SEPARATOR);
            }
            last_was_separator = true;
        } else {
            out.push(c);
            last_was_separator = false;
        }
    }
    out
}

/// `Path.Combine(a, b)`: `b` alone when it is rooted, otherwise joined by one separator.
pub fn combine(a: &str, b: &str) -> String {
    if b.is_empty() {
        return a.to_owned();
    }
    if a.is_empty() || is_rooted(b) {
        return b.to_owned();
    }
    join(a, b)
}

/// `Path.Join(a, b)`: one separator between them unless `a` already ends with one.
pub fn join(a: &str, b: &str) -> String {
    if a.is_empty() {
        return b.to_owned();
    }
    if a.chars().next_back().is_some_and(is_separator) {
        format!("{a}{b}")
    } else {
        format!("{a}{SEPARATOR}{b}")
    }
}

/// `Path.GetFullPath`: relative paths are taken from the working folder, and `.`, `..`,
/// and repeated separators are worked out without looking at the disk. A path ending
/// in a separator keeps one. `None` where .NET throws (empty, or a NUL character).
pub fn full_path(path: &str) -> Option<String> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    if cfg!(windows) {
        return std::path::absolute(path)
            .ok()
            .and_then(|p| p.to_str().map(str::to_owned));
    }
    let whole = if is_rooted(path) {
        path.to_owned()
    } else {
        let cwd = std::env::current_dir().ok()?;
        join(cwd.to_str()?, path)
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in whole.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    let mut out = format!("/{}", parts.join("/"));
    if whole.ends_with('/') && out != "/" {
        out.push('/');
    }
    Some(out)
}

/// `Path.GetFullPath`, or the path unchanged where .NET would throw.
pub fn full_path_or_same(path: &str) -> String {
    full_path(path).unwrap_or_else(|| path.to_owned())
}

/// Trims separators from the end (`TrimEnd(DirectorySeparatorChar, AltDirectorySeparatorChar)`).
pub fn trim_end_separators(path: &str) -> &str {
    path.trim_end_matches(['/', SEPARATOR])
}

/// `Directory.Exists`.
pub fn directory_exists(path: &str) -> bool {
    !path.is_empty() && !path.contains('\0') && Path::new(path).is_dir()
}

/// `File.Exists`: there, and not a folder.
pub fn file_exists(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\0')
        && !path.ends_with(is_separator)
        && std::fs::metadata(path).is_ok_and(|m| !m.is_dir())
}

/// Why a folder couldn't be listed: no permission (`UnauthorizedAccessException`), or
/// anything else (`IOException`, with the system's message, which differs from .NET's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    Denied,
    Other(String),
}

fn list(path: &str, folders: bool) -> Result<Vec<String>, ListError> {
    if path.contains('\0') {
        return Err(ListError::Other("Null character in path.".into()));
    }
    let entries = std::fs::read_dir(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => ListError::Denied,
        _ => ListError::Other(e.to_string()),
    })?;
    Ok(entries
        .flatten()
        .filter(|e| e.path().is_dir() == folders)
        .map(|e| join(path, &e.file_name().to_string_lossy()))
        .collect())
}

/// `Directory.EnumerateDirectories(path)`: in the order the system lists them, links to
/// folders included, each as `path` joined with its name.
pub fn folders_in(path: &str) -> Result<Vec<String>, ListError> {
    list(path, true)
}

/// `Directory.EnumerateFiles(path)`: everything that isn't a folder.
pub fn files_in(path: &str) -> Result<Vec<String>, ListError> {
    list(path, false)
}

/// `List<T>.Sort(Comparison<T>)`: .NET's introsort, which can reorder items that compare
/// equal; copied step for step so equal items end up where .NET puts them.
pub fn dotnet_sort<T>(items: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering) {
    if items.len() > 1 {
        let depth = 2 * (items.len().ilog2() as i32 + 1);
        intro_sort(items, depth, cmp);
    }
}

fn swap_if_greater<T>(k: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering, i: usize, j: usize) {
    if cmp(&k[i], &k[j]) == Ordering::Greater {
        k.swap(i, j);
    }
}

fn intro_sort<T>(keys: &mut [T], mut depth: i32, cmp: &impl Fn(&T, &T) -> Ordering) {
    let mut size = keys.len();
    while size > 1 {
        let k = &mut keys[..size];
        if size <= 16 {
            match size {
                2 => swap_if_greater(k, cmp, 0, 1),
                3 => {
                    swap_if_greater(k, cmp, 0, 1);
                    swap_if_greater(k, cmp, 0, 2);
                    swap_if_greater(k, cmp, 1, 2);
                }
                _ => insertion_sort(k, cmp),
            }
            return;
        }
        if depth == 0 {
            heap_sort(k, cmp);
            return;
        }
        depth -= 1;
        let p = pick_pivot_and_partition(k, cmp);
        intro_sort(&mut k[p + 1..], depth, cmp);
        size = p;
    }
}

fn pick_pivot_and_partition<T>(k: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering) -> usize {
    let hi = k.len() - 1;
    let middle = hi >> 1;
    swap_if_greater(k, cmp, 0, middle);
    swap_if_greater(k, cmp, 0, hi);
    swap_if_greater(k, cmp, middle, hi);
    k.swap(middle, hi - 1);
    let pivot = hi - 1;
    let (mut left, mut right) = (0, hi - 1);
    while left < right {
        left += 1;
        while cmp(&k[left], &k[pivot]) == Ordering::Less {
            left += 1;
        }
        right -= 1;
        while cmp(&k[pivot], &k[right]) == Ordering::Less {
            right -= 1;
        }
        if left >= right {
            break;
        }
        k.swap(left, right);
    }
    if left != hi - 1 {
        k.swap(left, hi - 1);
    }
    left
}

fn heap_sort<T>(k: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering) {
    let n = k.len();
    for i in (1..=n >> 1).rev() {
        down_heap(k, i, n, cmp);
    }
    for i in (2..=n).rev() {
        k.swap(0, i - 1);
        down_heap(k, 1, i - 1, cmp);
    }
}

fn down_heap<T>(k: &mut [T], mut i: usize, n: usize, cmp: &impl Fn(&T, &T) -> Ordering) {
    // .NET holds the moving item aside; swapping it down step by step ends the same.
    while i <= n >> 1 {
        let mut child = 2 * i;
        if child < n && cmp(&k[child - 1], &k[child]) == Ordering::Less {
            child += 1;
        }
        if cmp(&k[i - 1], &k[child - 1]) != Ordering::Less {
            break;
        }
        k.swap(i - 1, child - 1);
        i = child;
    }
}

fn insertion_sort<T>(k: &mut [T], cmp: &impl Fn(&T, &T) -> Ordering) {
    for i in 0..k.len() - 1 {
        let mut j = i + 1;
        while j > 0 && cmp(&k[j], &k[j - 1]) == Ordering::Less {
            k.swap(j, j - 1);
            j -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn paths_like_dotnet() {
        // Measured with .NET 11 on Linux.
        for (p, full, dir, name, ext, stem) in [
            ("/a/b/", "/a/b/", Some("/a/b"), "", "", ""),
            ("/a/b/.", "/a/b", Some("/a/b"), ".", "", ""),
            ("/a/b/..", "/a", Some("/a/b"), "..", "", "."),
            ("/a//b", "/a/b", Some("/a"), "b", "", "b"),
            ("//a/b", "/a/b", Some("/a"), "b", "", "b"),
            ("/a/./b/../c", "/a/c", Some("/a/./b/.."), "c", "", "c"),
            ("/..", "/", Some("/"), "..", "", "."),
            ("/../x", "/x", Some("/.."), "x", "", "x"),
            ("/", "/", None, "", "", ""),
            ("/a/b/...", "/a/b/...", Some("/a/b"), "...", "", ".."),
            ("/a/.b", "/a/.b", Some("/a"), ".b", ".b", ""),
            ("/a/b//", "/a/b/", Some("/a/b"), "", "", ""),
        ] {
            assert_eq!(full_path(p).as_deref(), Some(full), "{p}");
            assert_eq!(directory_name(p).as_deref(), dir, "{p}");
            assert_eq!(file_name(p), name, "{p}");
            assert_eq!(extension(p), ext, "{p}");
            assert_eq!(file_stem(p), stem, "{p}");
        }
        assert_eq!(directory_name("~").as_deref(), Some(""));
        assert_eq!(directory_name(""), None);
        assert_eq!(full_path(""), None);
        assert_eq!(combine("/h", "/x"), "/x");
        assert_eq!(combine("/h/", "x"), "/h/x");
        assert_eq!(combine("/h", ""), "/h");
        assert_eq!(combine("", "x"), "x");
    }

    #[test]
    fn sort_like_dotnet() {
        // Three items are sorted by three compare-and-swaps, which can swap equal items
        // (.NET gives [A, B2, B1] for [B1, B2, A] when only the letter is compared).
        let mut v = vec![("B", 1), ("B", 2), ("A", 0)];
        dotnet_sort(&mut v, &|a, b| a.0.cmp(b.0));
        assert_eq!(v, [("A", 0), ("B", 2), ("B", 1)]);
        // Any size still sorts.
        let mut state = 7u64;
        for n in 0..200 {
            let mut v: Vec<u64> = (0..n)
                .map(|_| {
                    state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                    (state >> 33) % 10
                })
                .collect();
            dotnet_sort(&mut v, &|a, b| a.cmp(b));
            assert!(v.windows(2).all(|w| w[0] <= w[1]), "{n}");
        }
    }
}
