using PalCalc.SaveReader;
using PalCalc.SaveReader.SaveFile;
using Serilog;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// One Palworld world found on this computer.
/// </summary>
/// <param name="WorldFolder">The folder that holds <c>Level.sav</c>.</param>
/// <param name="Label">World name and in-game day when <c>LevelMeta.sav</c> could be read, otherwise the folder name.</param>
public sealed record DetectedSave(string WorldFolder, string Label, DateTime LastModified);

/// <summary>
/// Finds Steam saves without asking the user for a path.
/// </summary>
/// <remarks>
/// Windows keeps them in <c>%LOCALAPPDATA%\Pal\Saved\SaveGames</c>, the same folder the
/// original Windows app scans. On Linux, Palworld runs through Proton, so the same folder
/// sits inside the game's Proton prefix (Steam app id 1623730). The prefix lives in the
/// Steam library the game is installed in, so every library from
/// <c>steamapps/libraryfolders.vdf</c> is checked, for both native and Flatpak Steam.
/// Each <c>SaveGames</c> folder holds one folder per Steam user, and each of those holds
/// one folder per world.
/// </remarks>
public static class SaveLocator
{
    public const string PalworldSteamAppId = "1623730";

    private static readonly ILogger Logger = Log.ForContext(typeof(SaveLocator));

    private static readonly string[] ProtonSaveGamesParts =
        ["steamapps", "compatdata", PalworldSteamAppId, "pfx", "drive_c", "users", "steamuser", "AppData", "Local", "Pal", "Saved", "SaveGames"];

    /// <summary>
    /// Every world under the usual save folders for this OS, newest first.
    /// </summary>
    public static IReadOnlyList<DetectedSave> FindAll()
    {
        var home = Environment.GetFolderPath(Environment.SpecialFolder.UserProfile);
        var localAppData = OperatingSystem.IsWindows()
            ? Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData)
            : null;
        return FindAll(SaveGamesRoots(home, localAppData));
    }

    /// <summary>
    /// <c>SaveGames</c> folders that exist on this computer.
    /// </summary>
    /// <param name="home">The user's home folder, used for Linux Steam paths.</param>
    /// <param name="localAppData"><c>%LOCALAPPDATA%</c> on Windows; null elsewhere.</param>
    public static IReadOnlyList<string> SaveGamesRoots(string home, string? localAppData)
    {
        var roots = new List<string>();
        if (!string.IsNullOrWhiteSpace(localAppData))
            roots.Add(Path.Combine(localAppData, "Pal", "Saved", "SaveGames"));

        if (!string.IsNullOrWhiteSpace(home))
        {
            foreach (var library in SteamLibraries(home))
                roots.Add(Path.Combine([library, .. ProtonSaveGamesParts]));
        }

        return roots
            .Where(SafeDirectoryExists)
            .Select(Canonical)
            .Distinct(PathComparer)
            .ToList();
    }

    /// <summary>
    /// Worlds inside the given <c>SaveGames</c> folders, newest first.
    /// </summary>
    public static IReadOnlyList<DetectedSave> FindAll(IEnumerable<string> saveGamesRoots)
    {
        var found = new List<DetectedSave>();
        var seen = new HashSet<string>(PathComparer);
        foreach (var root in saveGamesRoots)
        {
            foreach (var world in WorldsUnder(root))
            {
                if (seen.Add(Canonical(world)))
                    found.Add(Describe(world));
            }
        }

        return found
            .OrderByDescending(save => save.LastModified)
            .ThenBy(save => save.Label, StringComparer.OrdinalIgnoreCase)
            .ToList();
    }

    /// <summary>
    /// Library paths listed in <c>libraryfolders.vdf</c>, plus the Steam folders themselves.
    /// </summary>
    public static IReadOnlyList<string> SteamLibraries(string home)
    {
        string[] steamFolders =
        [
            Path.Combine(home, ".local", "share", "Steam"),
            Path.Combine(home, ".steam", "steam"),
            Path.Combine(home, ".steam", "root"),
            Path.Combine(home, ".var", "app", "com.valvesoftware.Steam", ".local", "share", "Steam"),
            Path.Combine(home, ".var", "app", "com.valvesoftware.Steam", "data", "Steam"),
        ];

        var libraries = new List<string>();
        foreach (var steam in steamFolders.Where(SafeDirectoryExists))
        {
            libraries.Add(steam);
            var vdf = Path.Combine(steam, "steamapps", "libraryfolders.vdf");
            try
            {
                if (File.Exists(vdf))
                    libraries.AddRange(ParseLibraryFolders(File.ReadAllText(vdf)));
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                Logger.Debug(ex, "Couldn't read {Vdf}", vdf);
            }
        }

        return libraries
            .Where(SafeDirectoryExists)
            .Select(Canonical)
            .Distinct(PathComparer)
            .ToList();
    }

    /// <summary>
    /// Pulls every <c>"path"  "…"</c> value out of Steam's <c>libraryfolders.vdf</c>.
    /// Steam escapes backslashes in that file, so <c>\\</c> becomes one backslash.
    /// </summary>
    public static IReadOnlyList<string> ParseLibraryFolders(string vdf)
    {
        var paths = new List<string>();
        foreach (var rawLine in vdf.Split('\n'))
        {
            var parts = QuotedValues(rawLine.Trim());
            if (parts.Count == 2 && string.Equals(parts[0], "path", StringComparison.OrdinalIgnoreCase) && parts[1].Length > 0)
                paths.Add(parts[1]);
        }

        return paths;
    }

    private static List<string> QuotedValues(string line)
    {
        var values = new List<string>();
        var i = 0;
        while (i < line.Length)
        {
            var start = line.IndexOf('"', i);
            if (start < 0)
                break;

            var value = new System.Text.StringBuilder();
            var j = start + 1;
            var closed = false;
            while (j < line.Length)
            {
                var c = line[j];
                if (c == '\\' && j + 1 < line.Length)
                {
                    value.Append(line[j + 1]);
                    j += 2;
                    continue;
                }

                if (c == '"')
                {
                    closed = true;
                    break;
                }

                value.Append(c);
                j++;
            }

            if (!closed)
                break;

            values.Add(value.ToString());
            i = j + 1;
        }

        return values;
    }

    private static IEnumerable<string> WorldsUnder(string saveGamesRoot)
    {
        var worlds = new List<string>();
        try
        {
            foreach (var user in Directory.EnumerateDirectories(saveGamesRoot))
            {
                try
                {
                    foreach (var world in Directory.EnumerateDirectories(user))
                    {
                        if (HasLevelSave(world))
                            worlds.Add(world);
                    }
                }
                catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
                {
                    // One locked user folder shouldn't hide the others.
                    Logger.Debug(ex, "Couldn't list {User}", user);
                }
            }
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            Logger.Debug(ex, "Couldn't list {Root}", saveGamesRoot);
        }

        return worlds;
    }

    private static bool HasLevelSave(string folder)
    {
        try
        {
            return Directory.EnumerateFiles(folder).Any(file => SaveFolderResolver.IsLevelSaveFileName(Path.GetFileName(file)));
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }

    private static DetectedSave Describe(string world)
    {
        var modified = LastWrite(world);
        var label = Path.GetFileName(world);
        try
        {
            // LevelMeta is small. Reading only it gives the world name and day
            // without walking Level.sav. Its own file source starts no folder watcher.
            var meta = new LevelMetaSaveFile(new FilteredFileSource(world, name => name == "LevelMeta.sav"));
            if (meta.IsValid)
            {
                var options = meta.ReadGameOptions();
                if (!string.IsNullOrWhiteSpace(options?.WorldName))
                {
                    label = options.InGameDay > 0
                        ? $"{options.WorldName.Trim()} (Day {options.InGameDay})"
                        : options.WorldName.Trim();
                }
            }
        }
        catch (Exception ex)
        {
            Logger.Debug(ex, "Couldn't read LevelMeta.sav in {World}", world);
        }

        return new DetectedSave(Path.GetFullPath(world), label, modified);
    }

    private static DateTime LastWrite(string world)
    {
        try
        {
            var level = Directory.EnumerateFiles(world)
                .Where(file => SaveFolderResolver.IsLevelSaveFileName(Path.GetFileName(file)))
                .Select(File.GetLastWriteTime)
                .DefaultIfEmpty(Directory.GetLastWriteTime(world))
                .Max();
            return level;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return DateTime.MinValue;
        }
    }

    private static bool SafeDirectoryExists(string path)
    {
        try
        {
            return Directory.Exists(path);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return false;
        }
    }

    /// <summary>
    /// Full path with symlinks resolved, so <c>~/.steam/steam</c> and
    /// <c>~/.local/share/Steam</c> count as one library.
    /// </summary>
    private static string Canonical(string path)
    {
        var full = Path.GetFullPath(path).TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        try
        {
            var target = new DirectoryInfo(full).ResolveLinkTarget(returnFinalTarget: true);
            if (target is not null)
                return Path.GetFullPath(target.FullName).TrimEnd(Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
        }

        return full;
    }

    public static StringComparer PathComparer =>
        OperatingSystem.IsWindows() ? StringComparer.OrdinalIgnoreCase : StringComparer.Ordinal;
}
