namespace PalCalc.UI.Avalonia.BreedingTree;

/// <summary>
/// Shared sizes for the layout math and the card view. One width keeps every
/// column lined up; the height grows with the text we actually put on the card.
/// </summary>
public static class BreedingTreeMetrics
{
    // Wide enough for a circular portrait and two passive pills side by side.
    public const double NodeWidth = 320;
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
        string ownerText,
        string locationText,
        string detailText,
        int passiveCount,
        bool showIvs,
        string attacksText = "")
    {
        // Portrait row is 52. The text beside it can be taller once the owner,
        // location, and attempt lines are all present.
        var textLines = 1;
        if (ownerText.Length > 0)
            textLines++;
        textLines += WrappedLines(locationText, 36);
        textLines += WrappedLines(detailText, 36);
        var header = Math.Max(52, textLines * 16);
        var height = 16 + header;

        if (showIvs)
            height += 36;

        if (passiveCount > 0)
        {
            var rows = (passiveCount + 1) / 2;
            height += 8 + rows * 24;
        }

        if (attacksText.Length > 0)
            height += 6 + WrappedLines(attacksText, 44) * 16;

        // Padding and the 2px border, plus slack so a wrapped line cannot clip.
        return height + 18;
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
