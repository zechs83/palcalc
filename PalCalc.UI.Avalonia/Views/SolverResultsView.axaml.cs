using Avalonia.Controls;

namespace PalCalc.UI.Avalonia.Views;

public partial class SolverResultsView : UserControl
{
    public SolverResultsView()
    {
        InitializeComponent();
    }

    /// <summary>
    /// Moves the page scroller to the Run Solver button at the bottom of the
    /// settings block.
    /// </summary>
    public void ScrollToRun() => PageScroller.ScrollToEnd();
}
