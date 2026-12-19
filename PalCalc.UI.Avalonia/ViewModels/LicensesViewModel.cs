namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>One license text built into the app.</summary>
public sealed record LicenseDocument(string Title, string FileName, string Text);

/// <summary>
/// The license texts behind the About window's Licenses button: PalCalc's MIT license,
/// the third-party notices, and the GPL-3.0 text libooz is under. They're embedded in
/// the app because a single-file download has nowhere beside it to keep them.
/// </summary>
public sealed class LicensesViewModel : ViewModelBase
{
    public LicensesViewModel()
    {
        Documents =
        [
            Load("PalCalc (MIT License)", "LICENSE.txt"),
            Load("Third-party notices", "THIRD-PARTY-NOTICES.txt"),
            Load("GNU GPL 3.0 (libooz)", "GPL-3.0.txt"),
        ];
        Selected = Documents[0];
    }

    public IReadOnlyList<LicenseDocument> Documents { get; }

    public LicenseDocument Selected
    {
        get;
        set => SetProperty(ref field, value ?? Documents[0]);
    }

    private static LicenseDocument Load(string title, string fileName)
    {
        using var stream = typeof(LicensesViewModel).Assembly.GetManifestResourceStream("Licenses." + fileName);
        if (stream is null)
            return new LicenseDocument(title, fileName, $"{fileName} is missing from this build.");

        using var reader = new StreamReader(stream);
        return new LicenseDocument(title, fileName, reader.ReadToEnd());
    }
}
