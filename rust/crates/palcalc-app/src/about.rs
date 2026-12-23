//! What the About and Licenses overlays show. The wording is for Rusty PalCalc;
//! the C# About window is the reference for the credits, links, and disclaimer.

/// One piece of a credit line: plain text, or a link when `url` is set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutPart {
    pub text: String,
    pub url: Option<String>,
}

/// A line of the About overlay, made of text and links in reading order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutLine {
    pub parts: Vec<AboutPart>,
}

/// A translation and the people who contributed it to the original app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutTranslation {
    pub language: String,
    pub translators: Vec<AboutLine>,
}

/// Everything the About overlay shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AboutContent {
    pub title: String,
    pub version_label: String,
    pub edition_author: String,
    pub author: String,
    pub links: Vec<AboutLine>,
    pub disclaimer: Vec<String>,
    pub references: Vec<AboutLine>,
    pub libraries: Vec<AboutLine>,
    pub translations: Vec<AboutTranslation>,
    pub translations_note: String,
    pub made_with_slint: String,
    pub slint_url: String,
}

pub const REPO_URL: &str = "https://github.com/zechs83/palcalc";
pub const ORIGINAL_URL: &str = "https://github.com/tylercamp/palcalc";
pub const SLINT_URL: &str = "https://slint.dev";

/// "Version 0.1.0-beta": the package version exactly as tagged (semver).
pub fn version_label(package_version: &str) -> String {
    format!("Version {package_version}")
}

/// The About overlay's fixed text. `package_version` is the program's Cargo version.
pub fn content(package_version: &str) -> AboutContent {
    AboutContent {
        title: "Rusty PalCalc".into(),
        version_label: version_label(package_version),
        edition_author: "by zechs83".into(),
        author: "Based on the original PalCalc by Tyler Camp".into(),
        links: vec![
            line(vec![
                link("Bug Reports", &format!("{REPO_URL}/issues")),
                text(" | "),
                link("Releases", &format!("{REPO_URL}/releases")),
            ]),
            line(vec![
                text("Original PalCalc: "),
                link("github.com/tylercamp/palcalc", ORIGINAL_URL),
            ]),
        ],
        disclaimer: vec![
            "PalCalc is an independent project and is not affiliated with Palworld or Pocket Pair, Inc.".into(),
            "All Palworld assets are owned by Pocket Pair, Inc.".into(),
            "Rusty PalCalc is free software, provided as is with no warranty. Use it at your own risk.".into(),
        ],
        references: vec![
            line(vec![
                text("Latest "),
                link("data", &format!("{ORIGINAL_URL}/tree/main/PalCalc.GenDB")),
                text(" and "),
                link(
                    "Pal icons",
                    &format!("{ORIGINAL_URL}/tree/main/PalCalc.UI/Resources"),
                ),
            ]),
            line(vec![
                text("Scraped using "),
                link("CUE4Parse", "https://github.com/FabianFG/CUE4Parse"),
                text(" ("),
                link(
                    "Apache 2 License",
                    "https://github.com/FabianFG/CUE4Parse/blob/master/LICENSE",
                ),
                text(")"),
            ]),
            line(vec![
                text("Palworld "),
                link(
                    "mechanics",
                    &format!("{ORIGINAL_URL}/blob/main/PALWORLD-BREEDING-MECHANICS.md"),
                ),
            ]),
            line(vec![
                text("Reverse-engineered notes: "),
                link(
                    "research",
                    &format!("{ORIGINAL_URL}/blob/main/docres/research/palworld-breeding/README.md"),
                ),
                text(" using "),
                link("REA", "https://github.com/morluto/rea"),
                text(" ("),
                link(
                    "MIT License",
                    "https://github.com/morluto/rea/blob/main/LICENSE",
                ),
                text(")"),
            ]),
            line(vec![
                text("Save support based on "),
                link(
                    "palworld-save-tools",
                    "https://github.com/cheahjs/palworld-save-tools",
                ),
                text(" ("),
                link(
                    "MIT License",
                    "https://github.com/cheahjs/palworld-save-tools/blob/main/LICENSE",
                ),
                text(")"),
            ]),
        ],
        libraries: vec![
            library(
                "Slint",
                "https://github.com/slint-ui/slint",
                "GPL-3.0",
                "https://github.com/slint-ui/slint/blob/master/LICENSES/GPL-3.0-only.txt",
            ),
            library(
                "rfd",
                "https://github.com/PolyMeilex/rfd",
                "MIT License",
                "https://github.com/PolyMeilex/rfd/blob/master/LICENSE",
            ),
            library(
                "open",
                "https://github.com/Byron/open-rs",
                "MIT License",
                "https://github.com/Byron/open-rs/blob/main/LICENSE",
            ),
            library(
                "chrono",
                "https://github.com/chronotope/chrono",
                "MIT or Apache 2 License",
                "https://github.com/chronotope/chrono/blob/main/LICENSE.txt",
            ),
            library(
                "log",
                "https://github.com/rust-lang/log",
                "MIT or Apache 2 License",
                "https://github.com/rust-lang/log/blob/master/LICENSE-MIT",
            ),
            library(
                "image",
                "https://github.com/image-rs/image",
                "MIT or Apache 2 License",
                "https://github.com/image-rs/image/blob/main/LICENSE",
            ),
            library(
                "flate2",
                "https://github.com/rust-lang/flate2-rs",
                "MIT or Apache 2 License",
                "https://github.com/rust-lang/flate2-rs/blob/main/LICENSE-MIT",
            ),
            library(
                "rayon",
                "https://github.com/rayon-rs/rayon",
                "MIT or Apache 2 License",
                "https://github.com/rayon-rs/rayon/blob/main/LICENSE-MIT",
            ),
            line(vec![
                link(
                    "Oodle decoder, from ooz by zao/rarten",
                    "https://github.com/zao/ooz",
                ),
                text(" ("),
                link(
                    "GPL-3.0-or-later",
                    "https://www.gnu.org/licenses/gpl-3.0.html",
                ),
                text(")"),
            ]),
            line(vec![
                text("ooz was originally written by "),
                link("Powzix", "https://github.com/powzix/ooz"),
            ]),
        ],
        translations: vec![
            AboutTranslation {
                language: "中文 (简体) | zh-Hans".into(),
                translators: vec![
                    translator("在这251秒赌上我的一起", &format!("{ORIGINAL_URL}/pull/70")),
                    translator("Narugakuruga", &format!("{ORIGINAL_URL}/pull/87")),
                ],
            },
            AboutTranslation {
                language: "한국어 | ko".into(),
                translators: vec![translator("moroa2017", &format!("{ORIGINAL_URL}/pull/158"))],
            },
            AboutTranslation {
                language: "Türkçe | tr".into(),
                translators: vec![translator(
                    "Elderly-Emre",
                    &format!("{ORIGINAL_URL}/pull/180"),
                )],
            },
            AboutTranslation {
                language: "日本語 | ja".into(),
                translators: vec![translator("yknn-888", &format!("{ORIGINAL_URL}/pull/240"))],
            },
        ],
        translations_note: "These translations are from the original app. This program is in English for now.".into(),
        made_with_slint: "Made with Slint".into(),
        slint_url: SLINT_URL.into(),
    }
}

/// Every link in the About overlay, for tests.
pub fn all_links(about: &AboutContent) -> Vec<&AboutPart> {
    about
        .links
        .iter()
        .chain(about.references.iter())
        .chain(about.libraries.iter())
        .chain(
            about
                .translations
                .iter()
                .flat_map(|translation| translation.translators.iter()),
        )
        .flat_map(|line| line.parts.iter())
        .filter(|part| part.url.is_some())
        .collect()
}

/// Titles of the three license texts, in the order the Licenses overlay lists them.
pub const LICENSE_TITLES: [&str; 3] = [
    "Rusty PalCalc (GPL-3.0-or-later)",
    "Third-party notices",
    "GNU GPL 3.0",
];

fn text(value: &str) -> AboutPart {
    AboutPart {
        text: value.into(),
        url: None,
    }
}

fn link(label: &str, url: &str) -> AboutPart {
    AboutPart {
        text: label.into(),
        url: Some(url.into()),
    }
}

fn line(parts: Vec<AboutPart>) -> AboutLine {
    AboutLine { parts }
}

fn library(name: &str, url: &str, license: &str, license_url: &str) -> AboutLine {
    line(vec![
        link(name, url),
        text(" ("),
        link(license, license_url),
        text(")"),
    ])
}

fn translator(name: &str, pull_request: &str) -> AboutLine {
    line(vec![text(&format!("{name} ")), link("(1)", pull_request)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_label_shows_the_exact_version() {
        assert_eq!(version_label("0.1.0-beta"), "Version 0.1.0-beta");
        assert_eq!(version_label("0.1.0-beta.2"), "Version 0.1.0-beta.2");
    }

    #[test]
    fn credits_the_original_author_and_points_here() {
        let about = content("0.1.0-beta");
        assert_eq!(about.title, "Rusty PalCalc");
        assert_eq!(about.version_label, "Version 0.1.0-beta");
        assert_eq!(about.edition_author, "by zechs83");
        assert_eq!(about.author, "Based on the original PalCalc by Tyler Camp");
        let urls: Vec<_> = about
            .links
            .iter()
            .flat_map(|line| line.parts.iter())
            .filter_map(|part| part.url.as_deref())
            .collect();
        assert!(urls.contains(&"https://github.com/zechs83/palcalc/issues"));
        assert!(urls.contains(&"https://github.com/zechs83/palcalc/releases"));
        assert!(urls.contains(&"https://github.com/tylercamp/palcalc"));
    }

    #[test]
    fn every_link_is_https() {
        let about = content("0.1.0-beta");
        let links = all_links(&about);
        assert!(links.len() > 20);
        for link in links {
            let url = link.url.as_deref().unwrap();
            assert!(url.starts_with("https://"), "{url}");
        }
        assert!(about.slint_url.starts_with("https://"));
    }

    #[test]
    fn shows_the_pocket_pair_disclaimer_and_the_oodle_notice() {
        let about = content("0.1.0-beta");
        let disclaimer = about.disclaimer.join(" ");
        assert!(disclaimer.contains("not affiliated with Palworld or Pocket Pair, Inc."));
        assert!(disclaimer.contains("All Palworld assets are owned by Pocket Pair, Inc."));
        assert!(disclaimer.contains("provided as is with no warranty. Use it at your own risk."));
        let libraries: Vec<String> = about
            .libraries
            .iter()
            .map(|line| {
                line.parts
                    .iter()
                    .map(|part| part.text.as_str())
                    .collect::<String>()
            })
            .collect();
        assert!(libraries.iter().any(|line| line.contains("Slint")));
        assert!(
            libraries
                .iter()
                .any(|line| line.contains("Oodle") && line.contains("GPL-3.0-or-later"))
        );
        assert_eq!(about.made_with_slint, "Made with Slint");
    }

    #[test]
    fn keeps_the_original_translation_credits() {
        let about = content("0.1.0-beta");
        let languages: Vec<_> = about
            .translations
            .iter()
            .map(|translation| translation.language.split('|').nth(1).unwrap().trim())
            .collect();
        assert_eq!(languages, ["zh-Hans", "ko", "tr", "ja"]);
        let count: usize = about
            .translations
            .iter()
            .map(|translation| translation.translators.len())
            .sum();
        assert_eq!(count, 5);
    }

    #[test]
    fn license_titles_are_the_three_built_in_texts() {
        assert_eq!(
            LICENSE_TITLES,
            [
                "Rusty PalCalc (GPL-3.0-or-later)",
                "Third-party notices",
                "GNU GPL 3.0",
            ]
        );
    }
}
