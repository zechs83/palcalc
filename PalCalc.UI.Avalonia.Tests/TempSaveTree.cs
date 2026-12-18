namespace PalCalc.UI.Avalonia.Tests;

internal sealed class TempSaveTree : IDisposable
{
    public string Root { get; } = Path.Combine(Path.GetTempPath(), "palcalc-ui-" + Guid.NewGuid().ToString("N"));

    public TempSaveTree() => Directory.CreateDirectory(Root);

    public string DirectoryAt(params string[] parts)
    {
        var path = Path.Combine([Root, .. parts]);
        Directory.CreateDirectory(path);
        return path;
    }

    public string Touch(string directory, string fileName)
    {
        var path = Path.Combine(directory, fileName);
        File.WriteAllBytes(path, []);
        return path;
    }

    public void Dispose()
    {
        try
        {
            Directory.Delete(Root, recursive: true);
        }
        catch (IOException)
        {
        }
    }
}
