using Avalonia;
using Avalonia.Controls.ApplicationLifetimes;
using Avalonia.Platform.Storage;

namespace PalCalc.UI.Avalonia.Services;

public interface IFolderPicker
{
    /// <summary>
    /// Opens the system folder picker.
    /// </summary>
    /// <returns>The picked folder, or null if the user cancelled.</returns>
    /// <remarks>
    /// Throws <see cref="SaveLoadException"/> when the window isn't ready, or when the
    /// pick isn't a real filesystem path we can hand to <see cref="ISaveLoadService"/>.
    /// </remarks>
    Task<string?> PickFolderAsync();
}

public sealed class AvaloniaFolderPicker : IFolderPicker
{
    public async Task<string?> PickFolderAsync()
    {
        var window = (Application.Current?.ApplicationLifetime as IClassicDesktopStyleApplicationLifetime)?.MainWindow;
        if (window is null)
            throw new SaveLoadException("The folder picker isn't available yet. Paste the save path instead.");

        var storage = window.StorageProvider;
        if (!storage.CanOpen)
            throw new SaveLoadException("This system doesn't have a folder picker PalCalc can use. Paste the save path instead.");

        var folders = await storage.OpenFolderPickerAsync(new FolderPickerOpenOptions
        {
            Title = "Choose a Palworld save folder",
            AllowMultiple = false
        });

        if (folders.Count == 0)
            return null;

        // Some providers return a virtual item with no disk path. Level.sav has to be a real file.
        var path = folders[0].TryGetLocalPath();
        if (string.IsNullOrWhiteSpace(path))
            throw new SaveLoadException("That location isn't a normal folder on disk, so PalCalc can't read it. Pick a folder in your files, or paste the path.");

        return path;
    }
}
