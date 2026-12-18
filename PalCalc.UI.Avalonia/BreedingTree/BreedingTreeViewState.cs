namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// Zoom and scroll for the tree. The canvas is scaled by a layout transform
/// whose origin is the top-left, so <see cref="ScrollX"/> and <see cref="ScrollY"/>
/// are the ScrollViewer offset. A centered render transform would shove the
/// tree toward the bottom-right, which is the bug this model avoids.
/// </summary>
public readonly record struct BreedingTreeViewState(double Zoom, double ScrollX, double ScrollY)
{
    public static BreedingTreeViewState Identity { get; } = new(1, 0, 0);

    public static double ClampZoom(double zoom)
    {
        if (double.IsNaN(zoom) || double.IsInfinity(zoom))
            return 1;

        return Math.Clamp(zoom, BreedingTreeMetrics.MinZoom, BreedingTreeMetrics.MaxZoom);
    }

    public static double ClampFitZoom(double zoom)
    {
        if (double.IsNaN(zoom) || double.IsInfinity(zoom))
            return 1;

        return Math.Clamp(zoom, BreedingTreeMetrics.MinZoom, BreedingTreeMetrics.FitMaxZoom);
    }

    /// <summary>
    /// Scale the tree so it fills the viewport with <see cref="BreedingTreeMetrics.FitPadding"/>
    /// on each side, then center it. A 0-sized viewport is left alone; the caller
    /// fits again once layout has a real size.
    /// </summary>
    public static BreedingTreeViewState Fit(
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight)
    {
        if (contentWidth <= 0 || contentHeight <= 0 || viewportWidth <= 1 || viewportHeight <= 1)
            return Identity;

        var pad = BreedingTreeMetrics.FitPadding;
        var availableWidth = Math.Max(1, viewportWidth - pad * 2);
        var availableHeight = Math.Max(1, viewportHeight - pad * 2);
        var fit = Math.Min(availableWidth / contentWidth, availableHeight / contentHeight);
        var zoom = ClampFitZoom(fit);
        return Centered(zoom, contentWidth, contentHeight, viewportWidth, viewportHeight);
    }

    public static BreedingTreeViewState Centered(
        double zoom,
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight)
    {
        var scaledWidth = contentWidth * zoom;
        var scaledHeight = contentHeight * zoom;
        // When the scaled tree is smaller than the viewport, the view centers it
        // in the layout and the scroll offset stays at the origin.
        var scrollX = scaledWidth > viewportWidth ? (scaledWidth - viewportWidth) / 2 : 0;
        var scrollY = scaledHeight > viewportHeight ? (scaledHeight - viewportHeight) / 2 : 0;
        return new BreedingTreeViewState(zoom, scrollX, scrollY);
    }

    public BreedingTreeViewState ZoomAt(
        double factor,
        double anchorX,
        double anchorY,
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight)
    {
        if (factor <= 0 || double.IsNaN(factor) || double.IsInfinity(factor) || Zoom <= 0)
            return this;

        var next = ClampZoom(Zoom * factor);
        if (Math.Abs(next - Zoom) < 0.0000001)
            return this;

        // Keep the card under the cursor from sliding away while the scale changes.
        var before = Host(contentWidth, contentHeight, viewportWidth, viewportHeight, Zoom);
        var contentX = (ScrollX + anchorX - before.PadX) / Zoom;
        var contentY = (ScrollY + anchorY - before.PadY) / Zoom;

        var after = Host(contentWidth, contentHeight, viewportWidth, viewportHeight, next);
        var scrollX = contentX * next + after.PadX - anchorX;
        var scrollY = contentY * next + after.PadY - anchorY;
        return ClampScroll(next, scrollX, scrollY, contentWidth, contentHeight, viewportWidth, viewportHeight);
    }

    public BreedingTreeViewState Pan(
        double deltaX,
        double deltaY,
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight)
    {
        // Dragging right moves the cards right, which lowers the scroll offset.
        return ClampScroll(
            Zoom,
            ScrollX - deltaX,
            ScrollY - deltaY,
            contentWidth,
            contentHeight,
            viewportWidth,
            viewportHeight);
    }

    public BreedingTreeViewState ClampTo(
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight) =>
        ClampScroll(Zoom, ScrollX, ScrollY, contentWidth, contentHeight, viewportWidth, viewportHeight);

    public static BreedingTreeViewState ClampScroll(
        double zoom,
        double scrollX,
        double scrollY,
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight)
    {
        var host = Host(contentWidth, contentHeight, viewportWidth, viewportHeight, zoom);
        var maxX = Math.Max(0, host.Width - viewportWidth);
        var maxY = Math.Max(0, host.Height - viewportHeight);
        return new BreedingTreeViewState(
            zoom,
            Math.Clamp(scrollX, 0, maxX),
            Math.Clamp(scrollY, 0, maxY));
    }

    private static (double Width, double Height, double PadX, double PadY) Host(
        double contentWidth,
        double contentHeight,
        double viewportWidth,
        double viewportHeight,
        double zoom)
    {
        var scaledWidth = Math.Max(0, contentWidth * zoom);
        var scaledHeight = Math.Max(0, contentHeight * zoom);
        var width = Math.Max(viewportWidth, scaledWidth);
        var height = Math.Max(viewportHeight, scaledHeight);
        return (width, height, (width - scaledWidth) / 2, (height - scaledHeight) / 2);
    }
}
