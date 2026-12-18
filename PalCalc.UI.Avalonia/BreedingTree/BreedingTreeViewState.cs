namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// Zoom and pan for the tree canvas. Zoom is clamped. Fit centers the tree and
/// will shrink it to the viewport, but will not enlarge a small tree past 1x,
/// so a single owned pal stays a normal card in the middle.
/// </summary>
public readonly record struct BreedingTreeViewState(double Zoom, double OffsetX, double OffsetY)
{
    public static BreedingTreeViewState Identity { get; } = new(1, 0, 0);

    public static double ClampZoom(double zoom)
    {
        if (double.IsNaN(zoom) || double.IsInfinity(zoom))
            return 1;

        return Math.Clamp(zoom, BreedingTreeMetrics.MinZoom, BreedingTreeMetrics.MaxZoom);
    }

    public static BreedingTreeViewState Fit(
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight)
    {
        if (contentWidth <= 0 || contentHeight <= 0 || viewportWidth <= 1 || viewportHeight <= 1)
            return Identity;

        const double pad = 24;
        var availableWidth = Math.Max(1, viewportWidth - pad * 2);
        var availableHeight = Math.Max(1, viewportHeight - pad * 2);
        var fit = Math.Min(availableWidth / contentWidth, availableHeight / contentHeight);
        // 1x is enough for a short path. Zoom in is the button and the wheel, not Fit.
        var zoom = ClampZoom(Math.Min(1, fit));
        var drawnWidth = contentWidth * zoom;
        var drawnHeight = contentHeight * zoom;
        return new BreedingTreeViewState(
            zoom,
            (viewportWidth - drawnWidth) / 2,
            (viewportHeight - drawnHeight) / 2);
    }

    public BreedingTreeViewState ZoomAt(double factor, double anchorX, double anchorY)
    {
        if (factor <= 0 || double.IsNaN(factor) || double.IsInfinity(factor))
            return this;

        var next = ClampZoom(Zoom * factor);
        if (Math.Abs(next - Zoom) < 0.0000001 || Zoom <= 0)
            return this with { Zoom = next };

        // Keep the content point under the cursor from sliding away.
        var contentX = (anchorX - OffsetX) / Zoom;
        var contentY = (anchorY - OffsetY) / Zoom;
        return new BreedingTreeViewState(next, anchorX - contentX * next, anchorY - contentY * next);
    }

    public BreedingTreeViewState Pan(double deltaX, double deltaY) =>
        new(Zoom, OffsetX + deltaX, OffsetY + deltaY);
}
