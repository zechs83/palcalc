namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Posts work back to the thread that owns the window. The solver reports progress
/// from a background thread, and Avalonia only wants property changes on the UI thread.
/// </summary>
public interface IUiThread
{
    void Post(Action action);
}

/// <summary>
/// The real dispatcher. Constructing it does nothing until a search is running,
/// so unit tests can skip it and pass <see cref="InlineUiThread"/> instead.
/// </summary>
public sealed class AvaloniaUiThread : IUiThread
{
    public void Post(Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        // global:: because this project namespace is also named Avalonia, so a bare
        // Avalonia.Threading lookup hits PalCalc.UI.Avalonia instead of the toolkit.
        global::Avalonia.Threading.Dispatcher.UIThread.Post(action);
    }
}

/// <summary>
/// Runs the action immediately on the caller. Tests use this so a progress tick
/// is visible before the fake solver returns.
/// </summary>
public sealed class InlineUiThread : IUiThread
{
    public void Post(Action action)
    {
        ArgumentNullException.ThrowIfNull(action);
        action();
    }
}
