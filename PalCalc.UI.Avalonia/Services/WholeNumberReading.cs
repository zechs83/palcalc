using System.Globalization;

namespace PalCalc.UI.Avalonia.Services;

/// <summary>
/// Reads a text box as a whole number. A value outside the range is clamped so a
/// minus sign or an extra digit still leaves a number the rest of the app can store.
/// Empty or garbled text does not parse, and the caller keeps the previous number.
/// </summary>
public readonly record struct WholeNumberReading(bool Parsed, int Value, bool WasClamped)
{
    public static WholeNumberReading Read(string? text, int min, int max)
    {
        if (min > max)
            throw new ArgumentOutOfRangeException(nameof(min));

        if (string.IsNullOrWhiteSpace(text)
            || !int.TryParse(text.Trim(), NumberStyles.Integer, CultureInfo.InvariantCulture, out var parsed))
            return new WholeNumberReading(false, 0, false);

        var clamped = Math.Clamp(parsed, min, max);
        return new WholeNumberReading(true, clamped, clamped != parsed);
    }
}
