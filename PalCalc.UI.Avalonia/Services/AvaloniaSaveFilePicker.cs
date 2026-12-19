using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Platform.Storage;

namespace PalCalc.UI.Avalonia.Services;

public interface ISaveFilePicker
{
    /// <summary>
    /// Opens the system file picker so the user can see <c>Level.sav</c> in the save folder.
    /// </summary>
    /// <returns>The picked file, or null if the user cancelled. The caller turns that file into its save folder.</returns>
    /// <remarks>
    /// Throws <see cref="SaveLoadException"/> when the window isn't ready, or when the
    /// pick isn't a real filesystem path we can hand to <see cref="ISaveLoadService"/>.
    /// </remarks>
    Task<string?> PickSaveFileAsync();
}

public sealed class AvaloniaSaveFilePicker : ISaveFilePicker
{
    /// <summary>
    /// Dialog options for Browse. The first filter is the Palworld save; All files is there
    /// for a save the filter hid. Tests check this without opening a window.
    /// </summary>
    public static FilePickerOpenOptions CreateOpenOptions()
    {
        // Windows and Linux match these globs. "Level.sav" is named on its own so the
        // save is obvious next to other .sav files. macOS turns the globs into the "sav"
        // extension, so we don't also set a catch-all type like public.data: that would
        // show every file and make this filter the same as All files.
        var palworldSave = new FilePickerFileType("Palworld save")
        {
            Patterns = ["Level.sav", "*.sav"],
        };

        return new FilePickerOpenOptions
        {
            Title = "Select Palworld save (Level.sav)",
            AllowMultiple = false,
            FileTypeFilter = [palworldSave, FilePickerFileTypes.All],
            // Same instance as the first filter, so the dialog opens on Palworld saves.
            SuggestedFileType = palworldSave,
        };
    }

    public async Task<string?> PickSaveFileAsync()
    {
        var window = (Application.Current?.ApplicationLifetime as IClassicDesktopStyleApplicationLifetime)?.MainWindow;
        if (window is null)
            throw new SaveLoadException("The file picker isn't available yet. Pick a save from the list instead.");

        var storage = window.StorageProvider;
        if (!storage.CanOpen)
            throw new SaveLoadException("This system doesn't have a file picker PalCalc can use. Pick a save from the list instead.");

        var files = await storage.OpenFilePickerAsync(CreateOpenOptions());

        if (files.Count == 0)
            return null;

        // Some providers return a virtual item with no disk path. Level.sav has to be a real file.
        var path = files[0].TryGetLocalPath();
        if (string.IsNullOrWhiteSpace(path))
            throw new SaveLoadException("That location isn't a normal file on disk, so PalCalc can't read it. Pick Level.sav in your files instead.");

        return path;
    }
}
