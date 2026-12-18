namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Turns whatever the user typed or picked into the world folder <c>StandardSaveGame</c> expects.
/// </summary>
/// <remarks>
/// A world folder is the directory that contains <c>Level.sav</c> (and usually <c>Players/</c>).
/// Steam and dedicated servers nest that folder as <c>SaveGames/&lt;user id&gt;/&lt;world id&gt;/</c>.
/// We accept the world folder itself, a path to <c>Level.sav</c>, or a parent that contains
/// exactly one world. More than one world is ambiguous, so we ask the user to pick.
/// </remarks>
public static class SaveFolderResolver
{
    public static string ResolveWorldFolder(string? input) =>
        ResolveWorldFolder(input, Environment.GetFolderPath(Environment.SpecialFolder.UserProfile));

    /// <param name="homeDirectory">Used when <paramref name="input"/> starts with <c>~</c>. Tests pass their own.</param>
    public static string ResolveWorldFolder(string? input, string homeDirectory)
    {
        var path = Normalize(input, homeDirectory);
        if (path.Length == 0)
            throw new SaveLoadException("Enter a save folder path, or use Browse to pick one.");

        if (File.Exists(path))
        {
            if (!IsLevelSaveFileName(Path.GetFileName(path)))
                throw new SaveLoadException("That file isn't a Palworld level save. Choose the folder that contains Level.sav, or choose the Level.sav file itself.");

            path = Path.GetDirectoryName(path) ?? path;
        }

        if (!Directory.Exists(path))
            throw new SaveLoadException($"Couldn't find \"{path}\". Check the spelling, or browse to the folder.");

        try
        {
            if (IsWorldFolder(path))
                return Path.GetFullPath(path);

            var direct = FindWorldFolders(path);
            if (direct.Count == 1)
                return Path.GetFullPath(direct[0]);
            if (direct.Count > 1)
                throw new SaveLoadException(MultipleWorldsMessage(direct));

            // One level further covers SaveGames/<user id>/<world id>/ when the user
            // picked the SaveGames folder instead of a single world.
            var nested = new List<string>();
            foreach (var child in Directory.EnumerateDirectories(path))
                nested.AddRange(FindWorldFolders(child));

            nested.Sort((a, b) => StringComparer.OrdinalIgnoreCase.Compare(Path.GetFileName(a), Path.GetFileName(b)));
            if (nested.Count == 1)
                return Path.GetFullPath(nested[0]);
            if (nested.Count > 1)
                throw new SaveLoadException(MultipleWorldsMessage(nested));
        }
        catch (SaveLoadException)
        {
            throw;
        }
        catch (UnauthorizedAccessException)
        {
            throw new SaveLoadException($"PalCalc doesn't have permission to read \"{path}\".");
        }
        catch (IOException ex)
        {
            throw new SaveLoadException($"PalCalc couldn't read \"{path}\". {ex.Message}");
        }

        throw new SaveLoadException("That folder doesn't look like a Palworld save. Choose the folder that contains Level.sav. There's usually a Players folder next to it.");
    }

    /// <summary>
    /// Matches <c>StandardSaveGame</c>'s rule for <c>Level.sav</c>, including siblings like <c>Level-1.sav</c>.
    /// <c>LevelMeta.sav</c> does not match, because the character after "Level" is "M".
    /// </summary>
    internal static bool IsLevelSaveFileName(string fileName)
    {
        if (Path.GetExtension(fileName) != ".sav")
            return false;

        const string stem = "Level";
        var baseName = Path.GetFileNameWithoutExtension(fileName);
        if (!baseName.StartsWith(stem, StringComparison.Ordinal))
            return false;
        if (baseName.Length == stem.Length)
            return true;

        var marker = baseName[stem.Length];
        return marker is '-' or '_' or >= '0' and <= '9';
    }

    private static string Normalize(string? input, string homeDirectory)
    {
        if (string.IsNullOrWhiteSpace(input))
            return "";

        var path = input.Trim().Trim('"');
        while (path.Length > 1 && (path[^1] == '/' || path[^1] == '\\'))
            path = path[..^1];

        if (path == "~" || path.StartsWith("~/", StringComparison.Ordinal) || path.StartsWith("~\\", StringComparison.Ordinal))
        {
            var rest = path.Length == 1 ? "" : path[2..];
            path = string.IsNullOrEmpty(rest) ? homeDirectory : Path.Combine(homeDirectory, rest);
        }

        return path;
    }

    private static bool IsWorldFolder(string directory) =>
        Directory.EnumerateFiles(directory).Any(file => IsLevelSaveFileName(Path.GetFileName(file)));

    private static List<string> FindWorldFolders(string directory)
    {
        var worlds = new List<string>();
        foreach (var child in Directory.EnumerateDirectories(directory))
        {
            try
            {
                if (IsWorldFolder(child))
                    worlds.Add(child);
            }
            catch (UnauthorizedAccessException)
            {
                // A locked sibling shouldn't hide the world the user can actually open.
            }
            catch (IOException)
            {
            }
        }

        worlds.Sort((a, b) => StringComparer.OrdinalIgnoreCase.Compare(Path.GetFileName(a), Path.GetFileName(b)));
        return worlds;
    }

    private static string MultipleWorldsMessage(IReadOnlyList<string> worlds)
    {
        var lines = worlds.Take(8).Select(WorldLabel);
        var extra = worlds.Count > 8 ? $"{Environment.NewLine}• and {worlds.Count - 8} more" : "";
        return "That folder contains more than one world. Open the one you want, the folder that has Level.sav inside."
            + Environment.NewLine + Environment.NewLine
            + string.Join(Environment.NewLine, lines.Select(line => "• " + line))
            + extra;
    }

    private static string WorldLabel(string folder)
    {
        var name = Path.GetFileName(folder);
        var parent = Path.GetFileName(Path.GetDirectoryName(folder) ?? "");
        if (string.IsNullOrEmpty(parent))
            return name;

        return parent + Path.DirectorySeparatorChar + name;
    }
}

/// <summary>
/// A save-load problem we can explain in one sentence. The UI shows <see cref="Exception.Message"/> as-is.
/// </summary>
public sealed class SaveLoadException : Exception
{
    public SaveLoadException(string message) : base(message)
    {
    }

    public SaveLoadException(string message, Exception innerException) : base(message, innerException)
    {
    }
}
