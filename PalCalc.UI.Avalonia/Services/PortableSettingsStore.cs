using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using Serilog;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Reads and writes the remembered settings, the dashboard's Target Pals list, and the
/// Passive Skill Presets. The Target tab's editor is never saved.
/// </summary>
public interface ISettingsStore
{
    /// <summary>The folder the files live in. Shown in the notice when saving fails.</summary>
    string DataFolder { get; }

    /// <summary>
    /// A one-line message about a problem reading or writing the files, or empty.
    /// The app keeps working with defaults or in-memory settings when this is set.
    /// </summary>
    string Notice { get; }

    PortableSettings LoadSettings();

    TargetPalsFile LoadTargets();

    void SaveSettings(PortableSettings settings);

    void SaveTargets(TargetPalsFile targets);

    PassivePresetsFile LoadPresets();

    void SavePresets(PassivePresetsFile presets);
}

/// <summary>
/// Stores <c>settings.json</c>, <c>targets.json</c>, and <c>presets.json</c> in a <c>data</c> folder beside the
/// app, so a copied app folder carries its settings with it. Nothing is written under the
/// user's config directory.
/// </summary>
/// <remarks>
/// An AppImage runs from a read-only mount, so when the <c>APPIMAGE</c> variable is set the
/// folder goes next to the <c>.AppImage</c> file instead. Writes go to a temp file that is
/// then renamed over the old one, so a crash mid-write can't leave half a file. A file that
/// can't be parsed is copied to <c>*.bad.json</c> before defaults are used, so the next save
/// doesn't destroy what was in it.
/// </remarks>
public sealed class PortableSettingsStore : ISettingsStore
{
    public const string SettingsFileName = "settings.json";
    public const string TargetsFileName = "targets.json";
    public const string PresetsFileName = "presets.json";

    private static readonly ILogger Logger = Log.ForContext<PortableSettingsStore>();

    private readonly object _gate = new();
    private string _readNotice = "";
    private string _writeNotice = "";

    public PortableSettingsStore(string dataFolder)
    {
        ArgumentException.ThrowIfNullOrWhiteSpace(dataFolder);
        DataFolder = Path.GetFullPath(dataFolder);
    }

    public string DataFolder { get; }

    public string Notice
    {
        get
        {
            lock (_gate)
                return _writeNotice.Length > 0 ? _writeNotice : _readNotice;
        }
    }

    public string SettingsPath => Path.Combine(DataFolder, SettingsFileName);

    public string TargetsPath => Path.Combine(DataFolder, TargetsFileName);

    public string PresetsPath => Path.Combine(DataFolder, PresetsFileName);

    /// <summary>
    /// <c>data/</c> beside the running app, or beside the <c>.AppImage</c> file when the app
    /// runs from an AppImage mount.
    /// </summary>
    public static string DefaultDataFolder() =>
        DefaultDataFolder(AppContext.BaseDirectory, Environment.GetEnvironmentVariable("APPIMAGE"));

    /// <param name="appImagePath">The <c>APPIMAGE</c> variable. Tests pass their own.</param>
    public static string DefaultDataFolder(string appFolder, string? appImagePath)
    {
        if (!string.IsNullOrWhiteSpace(appImagePath))
        {
            var beside = Path.GetDirectoryName(appImagePath.Trim());
            if (!string.IsNullOrEmpty(beside))
                return Path.Combine(beside, "data");
        }

        return Path.Combine(appFolder, "data");
    }

    public PortableSettings LoadSettings()
    {
        var loaded = Read(SettingsPath, PortableSettingsJsonContext.Default.PortableSettings) ?? new PortableSettings();
        loaded.RecentSaves ??= [];
        return loaded;
    }

    public TargetPalsFile LoadTargets()
    {
        var loaded = Read(TargetsPath, PortableSettingsJsonContext.Default.TargetPalsFile) ?? new TargetPalsFile();
        loaded.Targets ??= [];
        return loaded;
    }

    public void SaveSettings(PortableSettings settings)
    {
        ArgumentNullException.ThrowIfNull(settings);
        Write(SettingsPath, settings, PortableSettingsJsonContext.Default.PortableSettings);
    }

    public void SaveTargets(TargetPalsFile targets)
    {
        ArgumentNullException.ThrowIfNull(targets);
        Write(TargetsPath, targets, PortableSettingsJsonContext.Default.TargetPalsFile);
    }

    public PassivePresetsFile LoadPresets()
    {
        var loaded = Read(PresetsPath, PortableSettingsJsonContext.Default.PassivePresetsFile) ?? new PassivePresetsFile();
        loaded.Presets ??= [];
        return loaded;
    }

    public void SavePresets(PassivePresetsFile presets)
    {
        ArgumentNullException.ThrowIfNull(presets);
        Write(PresetsPath, presets, PortableSettingsJsonContext.Default.PassivePresetsFile);
    }

    private T? Read<T>(string path, JsonTypeInfo<T> type) where T : class
    {
        try
        {
            if (!File.Exists(path))
                return null;

            using var stream = File.OpenRead(path);
            return JsonSerializer.Deserialize(stream, type);
        }
        catch (JsonException ex)
        {
            Logger.Warning(ex, "Couldn't parse {Path}; using defaults", path);
            KeepBadCopy(path);
            SetReadNotice($"{Path.GetFileName(path)} couldn't be read, so defaults are in use. The old file was kept as {Path.GetFileNameWithoutExtension(path)}.bad.json.");
            return null;
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            Logger.Warning(ex, "Couldn't open {Path}; using defaults", path);
            SetReadNotice($"{Path.GetFileName(path)} couldn't be opened, so defaults are in use. {ex.Message}");
            return null;
        }
    }

    private void Write<T>(string path, T value, JsonTypeInfo<T> type)
    {
        var temp = path + ".tmp";
        try
        {
            Directory.CreateDirectory(DataFolder);
            using (var stream = File.Create(temp))
                JsonSerializer.Serialize(stream, value, type);
            File.Move(temp, path, overwrite: true);

            lock (_gate)
                _writeNotice = "";
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            Logger.Warning(ex, "Couldn't write {Path}", path);
            TryDelete(temp);
            lock (_gate)
                _writeNotice = $"Settings can't be saved in {DataFolder}, so changes last until the app closes. Move the app to a folder you can write to.";
        }
    }

    private void SetReadNotice(string message)
    {
        lock (_gate)
            _readNotice = message;
    }

    private static void KeepBadCopy(string path)
    {
        try
        {
            var bad = Path.Combine(
                Path.GetDirectoryName(path) ?? "",
                Path.GetFileNameWithoutExtension(path) + ".bad.json");
            File.Copy(path, bad, overwrite: true);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            Logger.Warning(ex, "Couldn't keep a copy of {Path}", path);
        }
    }

    private static void TryDelete(string path)
    {
        try
        {
            if (File.Exists(path))
                File.Delete(path);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
        }
    }
}

/// <summary>
/// Keeps nothing on disk. Used by tests and by any caller that doesn't want persistence.
/// </summary>
public sealed class InMemorySettingsStore : ISettingsStore
{
    public PortableSettings Settings { get; set; } = new();

    public TargetPalsFile Targets { get; set; } = new();

    public int SettingsWrites { get; private set; }

    public int TargetWrites { get; private set; }

    public PassivePresetsFile Presets { get; set; } = new();

    public int PresetWrites { get; private set; }

    public string DataFolder => "";

    public string Notice { get; set; } = "";

    public PortableSettings LoadSettings() => Settings;

    public TargetPalsFile LoadTargets() => Targets;

    public void SaveSettings(PortableSettings settings)
    {
        Settings = settings;
        SettingsWrites++;
    }

    public void SaveTargets(TargetPalsFile targets)
    {
        Targets = targets;
        TargetWrites++;
    }

    public PassivePresetsFile LoadPresets() => Presets;

    public void SavePresets(PassivePresetsFile presets)
    {
        Presets = presets;
        PresetWrites++;
    }
}
