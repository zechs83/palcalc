namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// Which portrait to draw. HasIcon is false when the species (or variant) has
/// no file; the card then shows <see cref="Initials"/> instead of crashing.
/// </summary>
public readonly record struct PalIconMatch(bool HasIcon, string? ResourceUri, string Initials);

/// <summary>
/// Maps a pal's InternalName onto the portraits linked from PalCalc.UI.
/// The WPF project names each file "{InternalName}.png". We only report a hit
/// when that file is in the set the caller already found.
/// </summary>
public static class PalIconLookup
{
    public const string ResourcePrefix = "avares://PalCalc.UI.Avalonia/Assets/Pals/";

    public static PalIconMatch Match(string? internalName, string? displayName, IReadOnlySet<string>? availableFileNames)
    {
        var initials = Initials(displayName, internalName);
        var file = FileName(internalName);
        // Resource names are case-sensitive on Linux. Use the casing we actually
        // embedded, not whatever the caller typed.
        var actual = FindFile(file, availableFileNames);
        if (actual is not null)
            return new PalIconMatch(true, ResourcePrefix + actual, initials);

        return new PalIconMatch(false, null, initials);
    }

    private static string? FindFile(string? file, IReadOnlySet<string>? availableFileNames)
    {
        if (file is null || availableFileNames is null || availableFileNames.Count == 0)
            return null;
        if (availableFileNames.Contains(file))
        {
            foreach (var name in availableFileNames)
            {
                if (string.Equals(name, file, StringComparison.Ordinal))
                    return name;
            }
        }

        foreach (var name in availableFileNames)
        {
            if (string.Equals(name, file, StringComparison.OrdinalIgnoreCase))
                return name;
        }

        return null;
    }

    public static string? FileName(string? internalName)
    {
        var trimmed = (internalName ?? "").Trim();
        if (trimmed.Length == 0)
            return null;

        // A crafted name must not escape the portraits folder.
        if (trimmed.Contains('/', StringComparison.Ordinal) || trimmed.Contains('\\', StringComparison.Ordinal))
            return null;
        if (trimmed.Contains("..", StringComparison.Ordinal))
            return null;

        return trimmed + ".png";
    }

    public static string Initials(string? displayName, string? internalName)
    {
        var source = string.IsNullOrWhiteSpace(displayName) ? internalName : displayName;
        if (string.IsNullOrWhiteSpace(source))
            return "?";

        var words = source.Split([' ', '-', '_'], StringSplitOptions.RemoveEmptyEntries);
        if (words.Length == 0)
            return "?";
        if (words.Length == 1)
        {
            var word = words[0];
            return word.Length == 1
                ? char.ToUpperInvariant(word[0]).ToString()
                : char.ToUpperInvariant(word[0]).ToString();
        }

        return string.Concat(char.ToUpperInvariant(words[0][0]), char.ToUpperInvariant(words[1][0]));
    }
}
