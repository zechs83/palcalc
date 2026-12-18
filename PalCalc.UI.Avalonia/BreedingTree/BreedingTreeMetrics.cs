namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// Shared sizes for the layout math and the card view. One width keeps every
/// column lined up; the height grows with the text we actually put on the card.
/// </summary>
public static class BreedingTreeMetrics
{
    public const double NodeWidth = 280;
    public const double ColumnGap = 84;
    public const double RowGap = 22;
    public const double Margin = 28;

    public const double MinZoom = 0.35;
    public const double MaxZoom = 2.0;

    // Fit may enlarge a short path so it fills the tab, but stops at 1.5x.
    // The wheel and the zoom buttons can still go to MaxZoom.
    public const double FitMaxZoom = 1.5;

    // Breathing room between the cards and the viewport edge after a fit.
    public const double FitPadding = 28;

    public static double CardHeight(
        string nickname,
        string locationText,
        string detailText,
        int passiveCount,
        bool showIvs)
    {
        // 12 padding + 48 title row + 8 gap + 24 badge row.
        var height = 92d;
        if (nickname.Length > 0)
            height += 20;
        height += WrappedLines(locationText, 34) * 18d;
        height += WrappedLines(detailText, 34) * 18d;
        if (passiveCount > 0)
        {
            var rows = (passiveCount + 1) / 2;
            height += 8 + rows * 26d;
        }

        if (showIvs)
            height += 20;

        // Bottom padding, plus a little slack so a wrapped line can't clip the border.
        return height + 20;
    }

    private static int WrappedLines(string text, int charactersPerLine)
    {
        if (string.IsNullOrEmpty(text))
            return 0;

        var lines = 0;
        foreach (var part in text.Split('\n'))
            lines += Math.Max(1, (part.Length + charactersPerLine - 1) / charactersPerLine);

        return lines;
    }
}
