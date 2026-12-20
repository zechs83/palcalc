//! Decompresses the made-up samples in `testdata/` and checks every byte. The samples were
//! compressed by ooz's own compressor (pinned commit, see `make-samples.sh`) from the data
//! `sample_input` makes here, so CI can check Kraken and Mermaid without real saves.
//!
//! `PALCALC_OOZ_WRITE_INPUTS=<dir> cargo test -p palcalc-ooz --test samples write_inputs
//! -- --ignored` writes the inputs for `make-samples.sh`.

use std::path::{Path, PathBuf};

/// A small fixed random generator (xorshift64*), so inputs are the same everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn bytes(&mut self, n: usize) -> Vec<u8> {
        (0..n).map(|_| self.next() as u8).collect()
    }
}

const WORDS: &[&str] = &[
    "lamball",
    "cattiva",
    "chikipi",
    "foxparks",
    "pengullet",
    "depresso",
    "anubis",
    "the",
    "egg",
    "breeding",
    "passive",
    "skill",
    "work",
    "speed",
    "attack",
    "defense",
    "a",
    "of",
    "and",
    "to",
    "in",
    "is",
    "pal",
    "sphere",
    "base",
    "camp",
    "level",
    "ranch",
    "farm",
];

/// The sample inputs by name: each aims at different parts of the decoder.
pub fn sample_input(name: &str) -> Vec<u8> {
    let mut rng = Rng(0x9E3779B97F4A7C15 ^ name.len() as u64);
    match name {
        // Words: Huffman/tANS literals and many short matches.
        "text" => {
            let mut out = Vec::new();
            while out.len() < 150_000 {
                let w = WORDS[rng.below(WORDS.len() as u64) as usize];
                out.extend_from_slice(w.as_bytes());
                out.push(if rng.below(12) == 0 { b'\n' } else { b' ' });
            }
            out
        }
        // Random bytes: stored pieces.
        "random" => rng.bytes(40_000),
        // Mostly zeros with a few marks: one-byte blocks and very long matches.
        "sparse" => {
            let mut out = vec![0u8; 700_000];
            for _ in 0..40 {
                let at = rng.below(out.len() as u64) as usize;
                out[at] = rng.next() as u8 | 1;
            }
            out
        }
        // Records like a save file: ids, counters, small floats. Delta literals.
        "records" => {
            let ids: Vec<Vec<u8>> = (0..64).map(|_| rng.bytes(16)).collect();
            let mut out = Vec::new();
            let mut counter = 0u32;
            while out.len() < 600_000 {
                out.extend_from_slice(&ids[rng.below(64) as usize]);
                counter += 1 + rng.below(3) as u32;
                out.extend_from_slice(&counter.to_le_bytes());
                let f = (rng.below(1000) as f32) * 0.25;
                out.extend_from_slice(&f.to_le_bytes());
                out.extend_from_slice(&(rng.below(200) as u16).to_le_bytes());
                out.extend_from_slice(b"PalName\0");
            }
            out
        }
        // A random block repeated 13 MB later: far offsets past 12 MB.
        "far" => {
            let block = rng.bytes(40_000);
            let mut out = block.clone();
            let filler: Vec<u8> = (0..251u8).collect();
            while out.len() < 13_000_000 {
                out.extend_from_slice(&filler);
            }
            out.extend_from_slice(&block);
            out
        }
        // Whole 256 KB blocks of one byte value.
        "zeros" => {
            let mut out = b"start".to_vec();
            out.resize(0x40000, 0);
            out.resize(0x40000 * 3, 0x55);
            out.extend_from_slice(b"end");
            out
        }
        // Slowly changing 16-bit numbers with repeats: delta literals.
        "wave" => {
            let mut out = Vec::new();
            let mut phase = 0.0f64;
            while out.len() < 150_000 {
                phase += 0.013;
                let v = (phase.sin() * 9000.0 + (phase * 7.3).sin() * 600.0) as i16
                    + rng.below(5) as i16;
                out.extend_from_slice(&v.to_le_bytes());
            }
            out
        }
        // Four letters: Huffman tables in the short (old) form.
        "letters" => (0..200_000)
            .map(|_| b"ACGT"[rng.below(4) as usize])
            .collect(),
        // One half packs well, the other doesn't: a stored piece.
        "half" => {
            let mut out = Vec::new();
            while out.len() < 0x20000 {
                out.extend_from_slice(WORDS[rng.below(WORDS.len() as u64) as usize].as_bytes());
            }
            out.truncate(0x20000);
            out.extend(rng.bytes(0x8000));
            out
        }
        "tiny" => b"Lamball".to_vec(),
        "short" => (0..300u32).map(|i| (i * i % 251) as u8).collect(),
        _ => panic!("no sample input {name}"),
    }
}

const INPUTS: &[&str] = &[
    "text", "random", "sparse", "records", "far", "zeros", "wave", "letters", "half", "tiny",
    "short",
];

fn testdata() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata")
}

/// Every `testdata/<input>.<compressor><level>.ooz`: an 8-byte size then ooz's output.
fn samples() -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(testdata())
        .expect("testdata folder")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "ooz"))
        .map(|p| {
            let input = p
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.split('.').next())
                .expect("sample name")
                .to_owned();
            (input, p)
        })
        .collect();
    found.sort();
    found
}

fn read_sample(path: &Path) -> (usize, Vec<u8>) {
    let file = std::fs::read(path).expect("sample");
    let size = u64::from_le_bytes(file[..8].try_into().expect("size")) as usize;
    (size, file[8..].to_vec())
}

#[test]
fn every_sample_decompresses_exactly() {
    let samples = samples();
    assert!(
        samples.len() >= 20,
        "testdata has only {} samples",
        samples.len()
    );
    for (input, path) in samples {
        let expected = sample_input(&input);
        let (size, compressed) = read_sample(&path);
        assert_eq!(size, expected.len(), "{}", path.display());
        let out = palcalc_ooz::decompress(&compressed, size)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            out == expected,
            "{} decompressed differently",
            path.display()
        );
    }
}

#[test]
fn both_kraken_and_mermaid_are_covered() {
    let names: Vec<String> = samples()
        .iter()
        .map(|(_, p)| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    for compressor in ["kraken", "mermaid", "selkie"] {
        assert!(
            names.iter().any(|n| n.contains(&format!(".{compressor}"))),
            "no {compressor} sample"
        );
    }
}

/// Cutting a sample short or adding bytes gives an error.
#[test]
fn wrong_lengths_give_errors() {
    for (_, path) in samples() {
        let (size, compressed) = read_sample(&path);
        let name = path.display();
        assert!(
            palcalc_ooz::decompress(&compressed[..compressed.len() - 1], size).is_err(),
            "{name} cut short"
        );
        let mut longer = compressed.clone();
        longer.push(0);
        assert!(
            palcalc_ooz::decompress(&longer, size).is_err(),
            "{name} longer"
        );
    }
}

/// Asking for one byte too many: ooz doesn't always notice (Mermaid makes up the last
/// byte), and neither does this crate. The real bytes must still be right.
#[test]
fn one_byte_too_many_keeps_the_real_bytes() {
    for (input, path) in samples() {
        let (size, compressed) = read_sample(&path);
        if let Ok(out) = palcalc_ooz::decompress(&compressed, size + 1) {
            assert_eq!(out.len(), size + 1);
            assert!(out[..size] == sample_input(&input), "{}", path.display());
        }
    }
}

/// Damaged samples: every result must be an error or some output, never a panic.
/// (Damage can still decode: Oodle has no checksums here, so it's not required to fail.)
#[test]
fn damaged_samples_never_panic() {
    let mut rng = Rng(12345);
    let samples = samples();
    let mut runs = 0;
    for (_, path) in &samples {
        let (size, compressed) = read_sample(path);
        if size > 2_000_000 {
            continue; // the big sample is slow to decode thousands of times
        }
        for _ in 0..150 {
            let mut damaged = compressed.clone();
            match rng.below(4) {
                0 => {
                    let at = rng.below(damaged.len() as u64) as usize;
                    damaged[at] ^= 1 << rng.below(8);
                }
                1 => {
                    for _ in 0..1 + rng.below(8) {
                        let at = rng.below(damaged.len() as u64) as usize;
                        damaged[at] = rng.next() as u8;
                    }
                }
                2 => {
                    let cut = rng.below(damaged.len() as u64) as usize;
                    damaged.truncate(cut);
                }
                _ => {
                    let at = rng.below(damaged.len() as u64) as usize;
                    let n = (1 + rng.below(16) as usize).min(damaged.len() - at);
                    let junk = rng.bytes(n);
                    damaged[at..at + n].copy_from_slice(&junk);
                }
            }
            let _ = palcalc_ooz::decompress(&damaged, size);
            runs += 1;
        }
    }
    assert!(runs >= 2000, "only {runs} damaged runs");
}

/// Writes the inputs for `make-samples.sh`.
#[test]
#[ignore = "writes sample inputs; run by make-samples.sh"]
fn write_inputs() {
    let dir = std::env::var("PALCALC_OOZ_WRITE_INPUTS").expect("PALCALC_OOZ_WRITE_INPUTS");
    for name in INPUTS {
        std::fs::write(Path::new(&dir).join(name), sample_input(name)).expect("write input");
    }
}

fn hex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

/// Multi-array blocks: ooz's compressor never writes them (it crashes at the levels that
/// would), so these two were put together by hand and checked with libooz. A Kraken block
/// with one byte-stream piece: a multi-array of two RLE arrays (256 'A's, 256 'B's) read in
/// turns, 128 bytes at a time. The first packs indexes and length sizes in one stored
/// block; the second uses a block for each.
#[test]
fn multi_array_blocks() {
    let expected = [[b'A'; 128], [b'B'; 128], [b'A'; 128], [b'B'; 128]].concat();
    for stream in [
        "8c0600001e5007fc001a82b3f80141b3f801420880800571727172000000000000000000",
        "8c060000245007fc002082b3f80141b3f801420800800501020102008004070707070000000000000000",
    ] {
        let out = palcalc_ooz::decompress(&hex(stream), 512).expect(stream);
        assert!(out == expected, "{stream}");
    }
}

/// A quantum stored at full size (the compressor writes an uncompressed block instead, so
/// this one is by hand, checked with libooz): Kraken and Mermaid headers, then "Lamba".
#[test]
fn full_size_stored_quantum() {
    for stream in ["8c060000044c616d6261", "8c0a0000044c616d6261"] {
        let out = palcalc_ooz::decompress(&hex(stream), 5).expect(stream);
        assert_eq!(out, b"Lamba");
    }
}

/// Leviathan, LZNA, and Bitknit blocks give `Unsupported`, not a wrong answer. (A block
/// stored at full size still works with any of them: it's a plain copy, as in ooz.)
#[test]
fn other_compressors_are_unsupported() {
    for (kind, name) in [(12u8, "Leviathan"), (5, "LZNA"), (11, "Bitknit")] {
        let stream = [0x8C, kind, 0, 0, 3, b'L', b'a', b'm', b'b'];
        match palcalc_ooz::decompress(&stream, 5) {
            Err(palcalc_ooz::Error::Unsupported(what)) => assert!(what.contains(name)),
            other => panic!("{name}: {other:?}"),
        }
    }
}
