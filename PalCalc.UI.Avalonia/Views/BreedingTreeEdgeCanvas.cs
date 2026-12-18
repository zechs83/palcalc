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
    private static readonly IPen Line = new Pen(new SolidColorBrush(Color.Parse("#7E93A8")), 2).ToImmutable();
    private static readonly IBrush Joint = new SolidColorBrush(Color.Parse("#5E7488")).ToImmutable();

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

            context.DrawGeometry(null, Line, geometry);
            context.DrawEllipse(Joint, null, new Point(edge.EndX, edge.EndY), 4, 4);
        }
    }
}
