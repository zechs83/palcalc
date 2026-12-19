namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>
/// One row in the Load save dropdown: a world found in the Steam save folder, a save
/// opened before, or the file the user just browsed to.
/// </summary>
public sealed class SaveChoice
{
    public SaveChoice(string path, string label, string source, DateTime? lastModified = null)
    {
        Path = path;
        Label = string.IsNullOrWhiteSpace(label) ? System.IO.Path.GetFileName(path) : label.Trim();
        Source = source;
        LastModified = lastModified;
    }

    /// <summary>The world folder that holds Level.sav.</summary>
    public string Path { get; }

    /// <summary>World name and day when known, otherwise the folder name.</summary>
    public string Label { get; }

    /// <summary>"Steam save", "Recent", or "Chosen file".</summary>
    public string Source { get; }

    public DateTime? LastModified { get; }

    /// <summary>Second line in the dropdown: where it came from and the folder.</summary>
    public string Detail => LastModified is DateTime modified && modified > DateTime.MinValue
        ? $"{Source} · saved {modified:g} · {Path}"
        : $"{Source} · {Path}";

    public override string ToString() => Label;
}
