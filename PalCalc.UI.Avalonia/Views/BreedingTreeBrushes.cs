using System.Globalization;
using Avalonia.Data.Converters;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Platform;
using PalCalc.UI.Avalonia.BreedingTree;

namespace PalCalc.UI.Avalonia.Views;

/// <summary>
/// Loads a linked portrait. A missing or unreadable file returns null so the
/// initials behind the image stay visible.
/// </summary>
public sealed class PalIconConverter : IValueConverter
{
    private static readonly Dictionary<string, Bitmap?> Cache = new(StringComparer.Ordinal);

    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        if (value is not string uri || uri.Length == 0)
            return null;

        if (Cache.TryGetValue(uri, out var cached))
            return cached;

        Bitmap? bitmap = null;
        try
        {
            using var stream = AssetLoader.Open(new Uri(uri));
            bitmap = new Bitmap(stream);
        }
        catch (Exception)
        {
            bitmap = null;
        }

        Cache[uri] = bitmap;
        return bitmap;
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}

/// <summary>Badge color for Owned, Wild, Bred, Surgery, and an owned pair.</summary>
public sealed class BreedingTreeSourceBrushConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        var color = value is BreedingTreeSource source
            ? source switch
            {
                BreedingTreeSource.Owned => Color.Parse("#1B6B93"),
                BreedingTreeSource.Composite => Color.Parse("#1B6B93"),
                BreedingTreeSource.Wild => Color.Parse("#2E7D4F"),
                BreedingTreeSource.Bred => Color.Parse("#6B4C9A"),
                BreedingTreeSource.Surgery => Color.Parse("#A15C07"),
                _ => Color.Parse("#5C6B7A"),
            }
            : Color.Parse("#5C6B7A");

        return new SolidColorBrush(color);
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}

/// <summary>Required passives read stronger than optional ones. Random stays neutral.</summary>
public sealed class BreedingTreePassiveBrushConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        var color = value is BreedingTreePassiveRole role
            ? role switch
            {
                BreedingTreePassiveRole.Required => Color.Parse("#1B6B93"),
                BreedingTreePassiveRole.Optional => Color.Parse("#5C6B7A"),
                BreedingTreePassiveRole.Random => Color.Parse("#8A6A2F"),
                _ => Color.Parse("#3E4C59"),
            }
            : Color.Parse("#3E4C59");

        return new SolidColorBrush(color);
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}
