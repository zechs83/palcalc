# palcalc-ooz

Unpacks Oodle Kraken and Mermaid data, the compression Palworld uses for its saves (`PlM` saves). Rusty PalCalc uses it through `palcalc-save`.

It is a Rust translation of the decoder in [ooz](https://github.com/zechs83/ooz) (commit `ff5aeb9e45e362e8d6bb1199aa82406285dd2a18`), the same code as the `libooz` library PalCalc Avalonia Edition ships. ooz was written by Powzix (2016) and later kept by rarten and zao; the copy at the link above is kept so the source stays available.

## License

GPL-3.0-or-later, like ooz (full text in [COPYING](COPYING)). The rest of the workspace is MIT, but a program that includes this crate is covered by the GPL as a whole: anyone who gets the program must also be able to get its source. See "Licenses" in [../../README.md](../../README.md).

## What it does

- **Kraken and Mermaid** (and Selkie, which uses the Mermaid format). Leviathan, LZNA, and Bitknit give `Error::Unsupported`.
- **Same bytes as libooz:** every real test save, and every sample in `testdata/`, unpacks to exactly what libooz gives.
- **Damaged data gives an error, never a crash.** There is no `unsafe` code and every read and write is checked. On damaged data libooz can crash, write outside its buffer, or fill the output with whatever memory follows its data; this crate returns `Error::Corrupt` in those cases. When both accept damaged data, they give the same bytes.
- **Speed:** about 1.5 times libooz's time over all the test saves, read once each (the largest world save, 39 MB unpacked: under 10 ms).

## Tests

- `tests/samples.rs` unpacks the samples in `testdata/` and checks every byte. They're made-up data (made by the test file itself) packed by ooz's own compressor from the pinned commit; `make-samples.sh` makes them again. Together they use every part of the decoder the compressor writes; two kinds it never writes (multi-array blocks, full-size stored blocks) are built by hand in the test and were checked against libooz. The tests also damage the samples thousands of times and check that nothing panics.
- `palcalc-save`'s `tests/csharp_parity.rs` packs the samples into save files and compares this crate with the C# app's reader, which calls libooz itself, and does the same for real saves when `PALCALC_TEST_SAVES` is set.
