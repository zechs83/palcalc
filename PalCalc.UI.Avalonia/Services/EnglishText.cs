namespace PalCalc.UI.Avalonia.Services;

/// <summary>Small English grammar helpers for on-screen sentences.</summary>
public static class EnglishText
{
    // Vowel letters that start with a "you" or "wuh" sound take "a": a Univolt, a one-off.
    private static readonly string[] ConsonantSoundingStarts = ["uni", "use", "eu", "one"];

    /// <summary>"a" or "an" for the word that follows, by its first sound: an Arsox, a Lamball, a Univolt.</summary>
    public static string IndefiniteArticle(string? word)
    {
        var text = (word ?? "").TrimStart();
        if (text.Length == 0 || !"aeiouAEIOU".Contains(text[0]))
            return "a";

        return ConsonantSoundingStarts.Any(start => text.StartsWith(start, StringComparison.OrdinalIgnoreCase))
            ? "a"
            : "an";
    }

    /// <summary>The word with "a" or "an" in front of it.</summary>
    public static string WithArticle(string? word) => $"{IndefiniteArticle(word)} {word}";
}
