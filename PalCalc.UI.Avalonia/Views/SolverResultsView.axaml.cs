using Avalonia;
using Avalonia.Controls;
using Avalonia.Threading;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Views;

public partial class SolverResultsView : UserControl
{
    private SolverResultsViewModel? _solve;

    public SolverResultsView()
    {
        InitializeComponent();
    }

    /// <summary>
    /// Moves the page scroller to the Run Solver button at the bottom of the
    /// settings block.
    /// </summary>
    public void ScrollToRun() => PageScroller.ScrollToEnd();

    /// <summary>
    /// Scrolls the page so the Breeding steps heading sits near the top, which
    /// leaves the path list and the selected path's steps on screen.
    /// </summary>
    public void ScrollToBreedingSteps()
    {
        if (!StepsHeader.IsEffectivelyVisible || PageScroller.Content is not Visual content)
            return;

        var top = StepsHeader.TranslatePoint(new Point(0, 0), content);
        if (top is null)
            return;

        var maxY = Math.Max(0, PageScroller.Extent.Height - PageScroller.Viewport.Height);
        var y = Math.Clamp(top.Value.Y - 8, 0, maxY);
        PageScroller.Offset = new Vector(PageScroller.Offset.X, y);
    }

    protected override void OnDataContextChanged(EventArgs e)
    {
        base.OnDataContextChanged(e);
        if (_solve is not null)
            _solve.RunFinishedWithPaths -= OnRunFinishedWithPaths;

        _solve = DataContext as SolverResultsViewModel;
        if (_solve is not null)
            _solve.RunFinishedWithPaths += OnRunFinishedWithPaths;
    }

    private void OnRunFinishedWithPaths(object? sender, EventArgs e) =>
        // The results grid only becomes visible with this change, so wait for the
        // layout pass before measuring where the heading landed.
        Dispatcher.UIThread.Post(ScrollToBreedingSteps, DispatcherPriority.Loaded);
}
