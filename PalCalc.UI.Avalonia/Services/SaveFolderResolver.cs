namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Turns whatever the user typed or picked into the world folder <c>StandardSaveGame</c> expects.
/// </summary>
/// <remarks>
/// A world folder is the directory that contains <c>Level.sav</c> (and usually <c>Players/</c>).
/// Steam and dedicated servers nest that folder as <c>SaveGames/&lt;user id&gt;/&lt;world id&gt;/</c>.
/// We accept the world folder itself, a path to <c>Level.sav</c>, any other file in that folder
/// (a player save under <c>Players/</c> included), or a parent that contains exactly one world.
/// More than one world is ambiguous, so we ask the user to pick.
/// </remarks>
public static class SaveFolderResolver
{
    public static string ResolveWorldFolder(string? input) =>
        ResolveWorldFolder(input, Environment.GetFolderPath(Environment.SpecialFolder.UserProfile));

    /// <param name="homeDirectory">Used when <paramref name="input"/> starts with <c>~</c>. Tests pass their own.</param>
    public static string ResolveWorldFolder(string? input, string homeDirectory)
    {
        var path = NormalizeSavePath(input, homeDirectory);
        if (path.Length == 0)
            throw new SaveLoadException("Enter a save folder path or a Level.sav path, or use Browse to pick Level.sav.");

        if (!Directory.Exists(path))
            throw new SaveLoadException($"Couldn't find \"{path}\". Check the spelling, or browse to Level.sav.");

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

        throw new SaveLoadException("That folder doesn't look like a Palworld save. Choose the folder that contains Level.sav, or choose the Level.sav file itself. There's usually a Players folder next to it.");
    }

    /// <summary>
    /// Cleans a typed or picked path into the folder the text box should show.
    /// </summary>
    /// <remarks>
    /// Quotes, surrounding whitespace, and a trailing slash come off first. A folder path
    /// stays that folder. <c>Level.sav</c>, or any file that actually sits inside the save
    /// (including one under <c>Players/</c>), becomes the save folder. This does not require
    /// the result to be a valid world; <see cref="ResolveWorldFolder"/> still checks that.
    /// </remarks>
    public static string NormalizeSavePath(string? input) =>
        NormalizeSavePath(input, Environment.GetFolderPath(Environment.SpecialFolder.UserProfile));

    /// <param name="homeDirectory">Used when <paramref name="input"/> starts with <c>~</c>. Tests pass their own.</param>
    public static string NormalizeSavePath(string? input, string homeDirectory)
    {
        var path = CleanUserPath(input, homeDirectory);
        if (path.Length == 0)
            return "";

        // A directory the user named is the directory they meant, even when a world
        // sits above it. Only a file path is allowed to climb to the save folder.
        if (IsExistingDirectory(path))
            return FullPath(path);

        if (!IsFileToUnwrap(path))
            return path;

        var parent = Path.GetDirectoryName(path);
        if (string.IsNullOrEmpty(parent))
            return path;

        try
        {
            return FullPath(NearestWorldFolder(parent) ?? parent);
        }
        catch (UnauthorizedAccessException)
        {
            return parent;
        }
        catch (IOException)
        {
            return parent;
        }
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

    private static string CleanUserPath(string? input, string homeDirectory)
    {
        if (string.IsNullOrWhiteSpace(input))
            return "";

        var path = input.Trim();
        // Copy/paste often wraps the path in quotes, sometimes twice. A path with a
        // quote in the middle is left alone because we only peel matching ends.
        while (path.Length >= 2
            && ((path[0] == '"' && path[^1] == '"') || (path[0] == '\'' && path[^1] == '\'')))
            path = path[1..^1].Trim();

        while (path.Length > 1 && (path[^1] == '/' || path[^1] == '\\'))
            path = path[..^1];

        if (path == "~" || path.StartsWith("~/", StringComparison.Ordinal) || path.StartsWith("~\\", StringComparison.Ordinal))
        {
            var rest = path.Length == 1 ? "" : path[2..];
            path = string.IsNullOrEmpty(rest) ? homeDirectory : Path.Combine(homeDirectory, rest);
        }

        return path;
    }

    private static bool IsFileToUnwrap(string path)
    {
        if (IsExistingFile(path))
            return true;

        // A pasted Level.sav path still names the folder even if that file isn't on disk yet.
        // Case can differ in a paste; the folder scan stays exact, matching StandardSaveGame.
        return NamesLevelSave(Path.GetFileName(path));
    }

    /// <summary>
    /// Same shape as <see cref="IsLevelSaveFileName"/>, but pasted paths can differ in case.
    /// </summary>
    private static bool NamesLevelSave(string? fileName)
    {
        if (string.IsNullOrEmpty(fileName))
            return false;
        if (IsLevelSaveFileName(fileName))
            return true;

        if (!Path.GetExtension(fileName).Equals(".sav", StringComparison.OrdinalIgnoreCase))
            return false;

        const string stem = "Level";
        var baseName = Path.GetFileNameWithoutExtension(fileName);
        if (!baseName.StartsWith(stem, StringComparison.OrdinalIgnoreCase))
            return false;
        if (baseName.Length == stem.Length)
            return true;

        var marker = baseName[stem.Length];
        return marker is '-' or '_' or >= '0' and <= '9';
    }

    /// <summary>
    /// <c>Level.sav</c> lives in the world folder. A player save lives one step down, in
    /// <c>Players/</c>. We stop after that, so a SaveGames folder still uses the
    /// "one world inside" search instead of grabbing some other <c>Level.sav</c> higher up.
    /// </summary>
    private static string? NearestWorldFolder(string directory)
    {
        var current = directory;
        for (var depth = 0; depth < 3 && !string.IsNullOrEmpty(current); depth++)
        {
            if (IsExistingDirectory(current) && IsWorldFolder(current))
                return current;

            var parent = Path.GetDirectoryName(current);
            if (string.IsNullOrEmpty(parent) || string.Equals(parent, current, StringComparison.Ordinal))
                break;

            current = parent;
        }

        return null;
    }

    private static bool IsExistingDirectory(string path)
    {
        try
        {
            return Directory.Exists(path);
        }
        catch (IOException)
        {
            return false;
        }
        catch (UnauthorizedAccessException)
        {
            return false;
        }
    }

    private static bool IsExistingFile(string path)
    {
        try
        {
            return File.Exists(path);
        }
        catch (IOException)
        {
            return false;
        }
        catch (UnauthorizedAccessException)
        {
            return false;
        }
    }

    private static string FullPath(string path)
    {
        try
        {
            return Path.GetFullPath(path);
        }
        catch (ArgumentException)
        {
            return path;
        }
        catch (NotSupportedException)
        {
            return path;
        }
        catch (IOException)
        {
            return path;
        }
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
