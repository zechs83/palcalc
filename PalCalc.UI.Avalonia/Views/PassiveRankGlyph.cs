using Avalonia;
using Avalonia.Controls;
using Avalonia.Media;
using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>
/// Chevron mark for a passive rank. Drawn as vectors so the arrows stay sharp
/// when the breeding tree is zoomed. The WPF icons are small bitmaps.
/// </summary>
public class PassiveRankGlyph : Control
{
    public static readonly StyledProperty<int> RankProperty =
        AvaloniaProperty.Register<PassiveRankGlyph, int>(nameof(Rank));

    public static readonly StyledProperty<PassiveTier> TierProperty =
        AvaloniaProperty.Register<PassiveRankGlyph, PassiveTier>(nameof(Tier));

    static PassiveRankGlyph()
    {
        AffectsRender<PassiveRankGlyph>(RankProperty, TierProperty);
    }

    public int Rank
    {
        get => GetValue(RankProperty);
        set => SetValue(RankProperty, value);
    }

    public PassiveTier Tier
    {
        get => GetValue(TierProperty);
        set => SetValue(TierProperty, value);
    }

    public override void Render(DrawingContext context)
    {
        base.Render(context);
        var count = PassiveTierClassifier.ChevronCount(Rank, Tier == PassiveTier.Random);
        var down = Rank < 0 && Tier != PassiveTier.Random;
        var brush = new SolidColorBrush(ColorFor(Tier)).ToImmutable();
        var pen = new Pen(brush, 1.4).ToImmutable();

        var width = Bounds.Width;
        var height = Bounds.Height;
        if (width <= 2 || height <= 2)
            return;

        var slot = Math.Min(5, height / Math.Max(1, count));
        var top = (height - slot * count) / 2;
        for (var i = 0; i < count; i++)
        {
            var y = top + i * slot;
            var geometry = new StreamGeometry();
            using (var figure = geometry.Open())
            {
                if (down)
                {
                    figure.BeginFigure(new Point(2, y + 1), false);
                    figure.LineTo(new Point(width / 2, y + slot - 1));
                    figure.LineTo(new Point(width - 2, y + 1));
                }
                else
                {
                    figure.BeginFigure(new Point(2, y + slot - 1), false);
                    figure.LineTo(new Point(width / 2, y + 1));
                    figure.LineTo(new Point(width - 2, y + slot - 1));
                }
            }

            context.DrawGeometry(null, pen, geometry);
        }

        // Rank 4 in the WPF icon set is the special mark. A small plus keeps
        // that tier distinct from the three gold chevrons.
        if (Tier == PassiveTier.Rainbow)
        {
            var plus = new Pen(brush, 1.2).ToImmutable();
            context.DrawLine(plus, new Point(width - 5, 2), new Point(width - 5, 8));
            context.DrawLine(plus, new Point(width - 8, 5), new Point(width - 2, 5));
        }
    }

    private static Color ColorFor(PassiveTier tier) => tier switch
    {
        PassiveTier.Rainbow => Color.Parse("#68FFD8"),
        PassiveTier.Gold => Color.Parse("#FFD83F"),
        PassiveTier.Negative => Color.Parse("#F73F3F"),
        PassiveTier.Random => Color.Parse("#9EA3B0"),
        _ => Color.Parse("#E6E7DF"),
    };
}
