using Avalonia.Platform;

namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// The portrait file names we can actually open. Prefer the WPF folder when this
/// process is running inside the repo (tests and `dotnet run`). A published build
/// that no longer sits next to that folder asks the embedded Avalonia resources.
/// </summary>
public static class PalIconCatalog
{
    private static readonly Lazy<IReadOnlySet<string>> Names = new(Discover);

    public static IReadOnlySet<string> FileNames => Names.Value;

    public static IReadOnlySet<string> Discover()
    {
        var fromDisk = ReadDirectory(FindPalsDirectory());
        if (fromDisk.Count > 0)
            return fromDisk;

        return ReadEmbedded();
    }

    public static string? FindPalsDirectory()
    {
        foreach (var start in new[] { AppContext.BaseDirectory, Directory.GetCurrentDirectory() })
        {
            if (string.IsNullOrWhiteSpace(start))
                continue;

            var dir = new DirectoryInfo(start);
            while (dir is not null)
            {
                var candidate = Path.Combine(dir.FullName, "PalCalc.UI", "Resources", "Pals");
                if (Directory.Exists(candidate))
                    return candidate;

                dir = dir.Parent;
            }
        }

        return null;
    }

    private static HashSet<string> ReadDirectory(string? directory)
    {
        var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        if (directory is null || !Directory.Exists(directory))
            return names;

        foreach (var path in Directory.EnumerateFiles(directory, "*.png"))
        {
            var name = Path.GetFileName(path);
            if (!string.IsNullOrEmpty(name))
                names.Add(name);
        }

        return names;
    }

    private static IReadOnlySet<string> ReadEmbedded()
    {
        try
        {
            var uris = AssetLoader.GetAssets(new Uri("avares://PalCalc.UI.Avalonia/Assets/Pals/"), null);
            var names = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            foreach (var uri in uris)
            {
                var name = Path.GetFileName(uri.LocalPath);
                if (!string.IsNullOrEmpty(name) && name.EndsWith(".png", StringComparison.OrdinalIgnoreCase))
                    names.Add(name);
            }

            return names;
        }
        catch (Exception)
        {
            // No Avalonia app, or the portraits were not linked. Cards fall back to initials.
            return new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        }
    }
}
