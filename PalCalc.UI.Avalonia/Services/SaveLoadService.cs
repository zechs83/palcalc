using PalCalc.Model;
using PalCalc.SaveReader;
using PalCalc.SaveReader.SaveFile;
using Serilog;

namespace PalCalc.UI.Avalonia.Services;

public interface ISaveLoadService
{
    /// <summary>
    /// Reads one Palworld world into memory.
    /// </summary>
    /// <param name="path">World folder, a <c>Level.sav</c> path or any other file in that folder, or a parent folder with exactly one world.</param>
    /// <remarks>
    /// Throws <see cref="SaveLoadException"/> with a message that can be shown as-is.
    /// The returned lists are plain model objects. The save's folder watcher is already disposed.
    /// </remarks>
    LoadedSave Load(string path);
}

/// <summary>
/// Snapshot of one world after <see cref="LevelSaveFile.ReadCharacterData"/>.
/// </summary>
public sealed class LoadedSave
{
    public required string WorldFolder { get; init; }
    public required string WorldName { get; init; }
    public string? HostPlayerName { get; init; }
    public int? HostPlayerLevel { get; init; }
    public int? InGameDay { get; init; }
    public bool IsServerSave { get; init; }
    public DateTime LastModified { get; init; }
    public required IReadOnlyList<PlayerInstance> Players { get; init; }
    public required IReadOnlyList<GuildInstance> Guilds { get; init; }
    public required IReadOnlyList<PalInstance> Pals { get; init; }
    // Bases and containers let the player filter match WPF: base and cage pals
    // belong to a guild, not only to OwnerPlayerId. Empty lists fall back to owner.
    public IReadOnlyList<BaseInstance> Bases { get; init; } = [];
    public IReadOnlyList<IPalContainer> PalContainers { get; init; } = [];
}

/// <summary>
/// Loads a world with the same calls the WPF app uses in <c>CachedSaveGame.FromSaveGame</c>,
/// without the WPF progress dialog.
/// </summary>
public sealed class SaveLoadService : ISaveLoadService
{
    private static readonly ILogger Logger = Log.ForContext<SaveLoadService>();

    public LoadedSave Load(string path)
    {
        var worldFolder = SaveFolderResolver.ResolveWorldFolder(path);
        StandardSaveGame? game = null;

        try
        {
            game = new StandardSaveGame(worldFolder);
            if (!game.IsValid)
            {
                if (IsOodleCompressed(game) && NativeOozMissing())
                {
                    throw new SaveLoadException(OozMissingMessage);
                }

                throw new SaveLoadException(
                    "PalCalc found that folder, but couldn't read Level.sav. The file may be empty, damaged, or not a Palworld save.");
            }

            // LevelMeta is missing on some partial saves. The WPF app ignores that
            // failure and still shows the pals, so we do the same.
            GameMeta? meta = null;
            if (game.LevelMeta.Exists)
            {
                try
                {
                    meta = game.LevelMeta.ReadGameOptions();
                }
                catch (Exception ex)
                {
                    Logger.Warning(ex, "LevelMeta.sav could not be read for {WorldFolder}", worldFolder);
                }
            }

            // Global palbox storage sits beside the world folder, in the user-id directory,
            // which is where DirectSavesLocation looks for GlobalPalStorage.sav.
            var parent = Path.GetDirectoryName(worldFolder);
            GlobalPalStorageSaveFile? globalPalbox = null;
            if (!string.IsNullOrEmpty(parent))
            {
                var gpsPath = Path.Combine(parent, "GlobalPalStorage.sav");
                if (File.Exists(gpsPath))
                    globalPalbox = new GlobalPalStorageSaveFile(new SingleFileSource(gpsPath));
            }

            var db = PalDB.LoadEmbedded();
            var data = game.Level.ReadCharacterData(db, GameSettings.Defaults, game.Players, globalPalbox);
            var worldName = string.IsNullOrWhiteSpace(meta?.WorldName)
                ? Path.GetFileName(worldFolder)
                : meta.WorldName;

            return new LoadedSave
            {
                WorldFolder = worldFolder,
                WorldName = worldName,
                HostPlayerName = meta?.PlayerName,
                HostPlayerLevel = meta?.PlayerLevel,
                InGameDay = meta is null ? null : meta.InGameDay,
                IsServerSave = meta?.IsServerSave ?? false,
                LastModified = game.LastModified,
                Players = data.Players ?? [],
                Guilds = data.Guilds ?? [],
                Pals = data.Pals ?? [],
                Bases = data.Bases ?? [],
                PalContainers = data.PalContainers ?? [],
            };
        }
        catch (SaveLoadException)
        {
            throw;
        }
        catch (Exception ex)
        {
            Logger.Error(ex, "Failed to load save at {WorldFolder}", worldFolder);
            throw new SaveLoadException(DescribeFailure(ex), ex);
        }
        finally
        {
            // StandardSaveGame starts a folder watcher as soon as the directory exists.
            // The pals are already copied into model objects, so the watcher can go.
            game?.Dispose();
        }
    }

    private static string DescribeFailure(Exception ex)
    {
        if (ex is DllNotFoundException)
            return "This save needs the libooz library, and it isn't available for this system. PalCalc includes it for 64-bit Windows and 64-bit Linux.";

        var detail = string.IsNullOrWhiteSpace(ex.Message)
            ? "The save reader didn't say why."
            : ex.Message.Trim();
        return "PalCalc couldn't finish reading this save. " + detail;
    }

    private static bool IsOodleCompressed(StandardSaveGame game)
    {
        try
        {
            var levelPath = game.Level.FilePaths.FirstOrDefault(File.Exists);
            if (levelPath is null)
                return false;

            using var stream = File.OpenRead(levelPath);
            return CompressedSAVHeader.Read(stream).CompressionType == SaveCompressionType.Oodle;
        }
        catch (Exception ex)
        {
            Logger.Debug(ex, "Couldn't check whether Level.sav uses Oodle");
            return false;
        }
    }

    /// <summary>
    /// Shown when a save needs libooz and it won't load. On Windows that's almost always
    /// the missing Visual C++ runtime libooz.dll depends on.
    /// </summary>
    public static string OozMissingMessage => OperatingSystem.IsWindows()
        ? "This save is compressed with Oodle, and the libooz library couldn't load. On Windows it needs the Microsoft Visual C++ Redistributable (x64). Install it from https://aka.ms/vc14/vc_redist.x64.exe, then try again."
        : "This save is compressed with Oodle, and the libooz library isn't available for this system. PalCalc includes it for 64-bit Windows and 64-bit Linux.";

    private static bool NativeOozMissing()
    {
        try
        {
            return LibOoz.IsMissingDependencies;
        }
        catch (Exception ex)
        {
            Logger.Warning(ex, "Couldn't load libooz");
            return true;
        }
    }
}
