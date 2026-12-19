using System.Collections;
using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>
/// Draws the cubic connectors under the cards. The layout already decided the
/// endpoints; this control only strokes them.
/// </summary>
public class BreedingTreeEdgeCanvas : Control
{
    // The light gray of the WPF breeding-tree edges, from the TreeEdgeBrush
    // resource in App.axaml.
    private static readonly IBrush Fallback = new SolidColorBrush(Color.Parse("#A9A9C0")).ToImmutable();

    public static readonly StyledProperty<IEnumerable?> EdgesProperty =
        AvaloniaProperty.Register<BreedingTreeEdgeCanvas, IEnumerable?>(nameof(Edges));

    static BreedingTreeEdgeCanvas()
    {
        AffectsRender<BreedingTreeEdgeCanvas>(EdgesProperty);
    }

    public IEnumerable? Edges
    {
        get => GetValue(EdgesProperty);
        set => SetValue(EdgesProperty, value);
    }

    public override void Render(DrawingContext context)
    {
        base.Render(context);
        if (Edges is null)
            return;

        var brush = this.TryFindResource("TreeEdgeBrush", ActualThemeVariant, out var found) && found is IBrush themed
            ? themed
            : Fallback;
        var line = new Pen(brush, 2);

        foreach (var item in Edges)
        {
            if (item is not BreedingTreeEdge edge)
                continue;

            var geometry = new StreamGeometry();
            using (var figure = geometry.Open())
            {
                figure.BeginFigure(new Point(edge.StartX, edge.StartY), false);
                figure.CubicBezierTo(
                    new Point(edge.Control1X, edge.Control1Y),
                    new Point(edge.Control2X, edge.Control2Y),
                    new Point(edge.EndX, edge.EndY));
            }

            context.DrawGeometry(null, line, geometry);

            // Arrow points into the child, which sits to the right of the parent.
            var arrow = new StreamGeometry();
            using (var figure = arrow.Open())
            {
                figure.BeginFigure(new Point(edge.EndX, edge.EndY), true);
                figure.LineTo(new Point(edge.EndX - 8, edge.EndY - 4));
                figure.LineTo(new Point(edge.EndX - 8, edge.EndY + 4));
            }

            context.DrawGeometry(brush, null, arrow);
        }
    }
}
