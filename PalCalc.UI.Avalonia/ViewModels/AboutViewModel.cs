namespace PalCalc.UI.Avalonia.ViewModels;

/// <summary>One piece of a credit line: plain text, or a link when <see cref="Url"/> is set.</summary>
public sealed record AboutPart(string Text, string? Url = null)
{
    public bool IsLink => Url is not null;

    public bool IsText => Url is null;

    public Uri? Uri => Url is null ? null : new Uri(Url);
}

/// <summary>A line of the About window, made of text and links in reading order.</summary>
public sealed record AboutLine(IReadOnlyList<AboutPart> Parts);

/// <summary>A translation and the people who contributed it.</summary>
public sealed record AboutTranslation(string Language, IReadOnlyList<AboutLine> Translators);

/// <summary>
/// Content for the About window: who wrote this edition and the original it is
/// based on, links, the Pocket Pair
/// disclaimer, references, the libraries this app uses (with their licenses), and
/// the translators credited by the original app. Fixed text; nothing is loaded.
/// </summary>
public sealed class AboutViewModel : ViewModelBase
{
    public const string RepoUrl = "https://github.com/zechs83/palcalc";
    public const string OriginalUrl = "https://github.com/tylercamp/palcalc";

    /// <summary>The program's name, also the main window title.</summary>
    public string Title => "PalCalc Avalonia Edition";

    /// <summary>"Version 1.0.0": the release this download is.</summary>
    public string VersionLabel => "Version " + Services.SelfCheck.AppVersion;

    /// <summary>Who wrote this edition.</summary>
    public string EditionAuthor => "by zechs83";

    /// <summary>The original app this edition is based on.</summary>
    public string Author => "Based on the original PalCalc by Tyler Camp";

    public IReadOnlyList<AboutLine> Links { get; } =
    [
        Line(Link("Bug Reports", RepoUrl + "/issues"), Text(" | "), Link("Releases", RepoUrl + "/releases")),
        Line(Text("Original PalCalc: "), Link("github.com/tylercamp/palcalc", OriginalUrl)),
    ];

    public IReadOnlyList<string> Disclaimer { get; } =
    [
        "PalCalc is an independent project and is not affiliated with Palworld or Pocket Pair, Inc.",
        "All Palworld assets are owned by Pocket Pair, Inc.",
    ];

    public IReadOnlyList<AboutLine> References { get; } =
    [
        Line(
            Text("Latest "), Link("data", OriginalUrl + "/tree/main/PalCalc.GenDB"),
            Text(" and "), Link("Pal icons", OriginalUrl + "/tree/main/PalCalc.UI/Resources"),
            Text(" scraped using "), Link("CUE4Parse", "https://github.com/FabianFG/CUE4Parse"),
            Text(" ("), Link("Apache 2 License", "https://github.com/FabianFG/CUE4Parse/blob/master/LICENSE"), Text(")")),
        Line(
            Text("Palworld "), Link("mechanics", OriginalUrl + "/blob/main/PALWORLD-BREEDING-MECHANICS.md"),
            Text(" were "), Link("reverse-engineered", OriginalUrl + "/blob/main/docres/research/palworld-breeding/README.md"),
            Text(" using "), Link("REA", "https://github.com/morluto/rea"),
            Text(" ("), Link("MIT License", "https://github.com/morluto/rea/blob/main/LICENSE"), Text(")")),
        Line(
            Text("Palworld save support based on "), Link("palworld-save-tools", "https://github.com/cheahjs/palworld-save-tools"),
            Text(" ("), Link("MIT License", "https://github.com/cheahjs/palworld-save-tools/blob/main/LICENSE"), Text(")")),
    ];

    public IReadOnlyList<AboutLine> Libraries { get; } =
    [
        Library("Avalonia UI", "https://github.com/AvaloniaUI/Avalonia",
            "MIT License", "https://github.com/AvaloniaUI/Avalonia/blob/master/licence.md"),
        Library("CommunityToolkit.Mvvm", "https://github.com/CommunityToolkit/dotnet",
            "MIT License", "https://github.com/CommunityToolkit/dotnet/blob/main/License.md"),
        Library("Serilog", "https://github.com/serilog/serilog",
            "Apache 2 License", "https://github.com/serilog/serilog/blob/main/LICENSE"),
        Library("Newtonsoft.Json", "https://github.com/JamesNK/Newtonsoft.Json",
            "MIT License", "https://github.com/JamesNK/Newtonsoft.Json/blob/master/LICENSE.md"),
        Library("SharpZipLib", "https://github.com/icsharpcode/SharpZipLib",
            "MIT License", "https://github.com/icsharpcode/SharpZipLib/blob/master/LICENSE.txt"),
        Library("Inter font by rsms", "https://github.com/rsms/inter",
            "SIL Open Font License 1.1", "https://github.com/rsms/inter/blob/master/LICENSE.txt"),
        Line(
            Link("ooz/libooz by zao/rarten", "https://github.com/zao/ooz"),
            Text(" ("),
            Link("GPL-3.0-or-later", "https://www.gnu.org/licenses/gpl-3.0.html"), Text(")")),
        Line(Text("ooz was originally written by "), Link("Powzix", "https://github.com/powzix/ooz")),
    ];

    public IReadOnlyList<AboutTranslation> Translations { get; } =
    [
        new("中文 (简体) | zh-Hans",
        [
            Translator("在这251秒赌上我的一起", OriginalUrl + "/pull/70"),
            Translator("Narugakuruga", OriginalUrl + "/pull/87"),
        ]),
        new("한국어 | ko", [Translator("moroa2017", OriginalUrl + "/pull/158")]),
        new("Türkçe | tr", [Translator("Elderly-Emre", OriginalUrl + "/pull/180")]),
        new("日本語 | ja", [Translator("yknn-888", OriginalUrl + "/pull/240")]),
    ];

    public string TranslationsNote =>
        "These translations are from the original app. This edition is in English for now.";

    /// <summary>Every link in the window, for tests.</summary>
    public IEnumerable<AboutPart> AllLinks =>
        Links.Concat(References).Concat(Libraries)
            .Concat(Translations.SelectMany(translation => translation.Translators))
            .SelectMany(line => line.Parts)
            .Where(part => part.IsLink);

    private static AboutPart Text(string text) => new(text);

    private static AboutPart Link(string text, string url) => new(text, url);

    private static AboutLine Line(params AboutPart[] parts) => new(parts);

    private static AboutLine Library(string name, string url, string license, string licenseUrl) =>
        Line(Link(name, url), Text(" ("), Link(license, licenseUrl), Text(")"));

    private static AboutLine Translator(string name, string pullRequest) =>
        Line(Text(name + " "), Link("(1)", pullRequest));
}
