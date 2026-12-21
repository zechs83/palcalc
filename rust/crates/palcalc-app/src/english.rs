//! Small English grammar helpers for on-screen sentences (C# `EnglishText`).

/// Vowel letters that start with a "you" or "wuh" sound take "a": a Univolt, a one-off.
const CONSONANT_SOUNDING_STARTS: [&str; 4] = ["uni", "use", "eu", "one"];

/// "a" or "an" for the word that follows, by its first sound: an Arsox, a Lamball, a Univolt.
pub fn indefinite_article(word: &str) -> &'static str {
    let text = word.trim_start();
    let Some(first) = text.chars().next() else {
        return "a";
    };
    if !"aeiouAEIOU".contains(first) {
        return "a";
    }
    let lower = text.to_lowercase();
    if CONSONANT_SOUNDING_STARTS
        .iter()
        .any(|start| lower.starts_with(start))
    {
        "a"
    } else {
        "an"
    }
}

/// The word with "a" or "an" in front of it.
pub fn with_article(word: &str) -> String {
    format!("{} {word}", indefinite_article(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn articles() {
        assert_eq!(with_article("Arsox"), "an Arsox");
        assert_eq!(with_article("Lamball"), "a Lamball");
        assert_eq!(with_article("Univolt"), "a Univolt");
        assert_eq!(with_article("Eikthyrdeer"), "an Eikthyrdeer");
        assert_eq!(with_article("Eudora"), "a Eudora");
        assert_eq!(indefinite_article(""), "a");
    }
}
