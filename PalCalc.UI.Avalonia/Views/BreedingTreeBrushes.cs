using System.Globalization;
using Avalonia;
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

/// <summary>Card outline. Surgery and wild catches get a quiet tint; the rest stay silver.</summary>
public sealed class BreedingTreeBorderBrushConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        var color = value is BreedingTreeSource source
            ? source switch
            {
                BreedingTreeSource.Surgery => Color.Parse("#C9A227"),
                BreedingTreeSource.Wild => Color.Parse("#6FBF8A"),
                _ => Color.Parse("#9EA3B0"),
            }
            : Color.Parse("#9EA3B0");

        return new SolidColorBrush(color);
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}

/// <summary>♂ cyan, ♀ pink, ⚤ purple, matching the WPF gender icons.</summary>
public sealed class BreedingTreeGenderBrushConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        var color = (value as string) switch
        {
            "Male" => Color.Parse("#38BDF8"),
            "Female" => Color.Parse("#F472B6"),
            _ => Color.Parse("#C084FC"),
        };

        return new SolidColorBrush(color);
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}

public sealed class PassiveTierBackgroundConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        if (value is PassiveTier.Rainbow)
        {
            return new LinearGradientBrush
            {
                StartPoint = new RelativePoint(0, 0.5, RelativeUnit.Relative),
                EndPoint = new RelativePoint(1, 0.5, RelativeUnit.Relative),
                GradientStops =
                {
                    new GradientStop(Color.Parse("#3D1B3A32"), 0),
                    new GradientStop(Color.Parse("#7A2A2458"), 1),
                },
            };
        }

        var color = value is PassiveTier tier
            ? tier switch
            {
                PassiveTier.Gold => Color.Parse("#3A3010"),
                PassiveTier.Negative => Color.Parse("#3A1518"),
                PassiveTier.Random => Color.Parse("#1A1B22"),
                _ => Color.Parse("#111217"),
            }
            : Color.Parse("#111217");

        return new SolidColorBrush(color);
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}

public sealed class PassiveTierBorderConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        var color = value is PassiveTier tier
            ? tier switch
            {
                PassiveTier.Rainbow => Color.Parse("#68FFD8"),
                PassiveTier.Gold => Color.Parse("#FFDD00"),
                PassiveTier.Negative => Color.Parse("#F73F3F"),
                PassiveTier.Random => Color.Parse("#5C6170"),
                _ => Color.Parse("#E6E7DF"),
            }
            : Color.Parse("#E6E7DF");

        return new SolidColorBrush(color);
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}

public sealed class PassiveTierForegroundConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
    {
        var color = value is PassiveTier tier
            ? tier switch
            {
                PassiveTier.Rainbow => Color.Parse("#68FFD8"),
                PassiveTier.Gold => Color.Parse("#FFD83F"),
                PassiveTier.Negative => Color.Parse("#FFB4B4"),
                PassiveTier.Random => Color.Parse("#9EA3B0"),
                _ => Color.Parse("#F0F0F0"),
            }
            : Color.Parse("#F0F0F0");

        return new SolidColorBrush(color);
    }

    public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        throw new NotSupportedException();
}

public sealed class RequiredPassiveWeightConverter : IValueConverter
{
    public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture) =>
        value is true ? FontWeight.Bold : FontWeight.Normal;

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
