// fuzzy-scores <pairs.json> <out> and passive-search <queries.json> <out>, for
// rust/crates/palcalc-app/tests/passive_search_parity.rs, and picker-search
// <queries.json> <out> for rust/crates/palcalc-app/tests/picker_search_parity.rs.
//
// fuzzy-scores: for each [a, b] pair, FuzzySharp's own scores (the package the original app
// uses, at the same version): [Ratio, PartialRatio, TokenSortRatio, TokenSetRatio,
// WeightedRatio], all without preprocessing, as the original calls them.
//
// passive-search: for each query, the internal names the original's Search Passive Skills
// window (PalCalc.UI PassivesSearchWindow, which doesn't build on Linux) lists, in its
// order. The rows and the match rule are copied from PassiveSkillViewModel (English names
// and descriptions) and PassivesSearchWindow.Matches. A missing description is searched as
// empty text, as the Rust side does (the original would fail on one).
//
// picker-search: for each query, the internal names the original's Target pickers list:
// {"species": [...], "passives": [...], "attacks": [...]}. The rule is copied from
// AutoCompleteComboBoxSearchSettings, and the searched texts from the pickers'
// TextSearch.TextPath: the Pal's label "Name (#12.1)" (PalViewModel.Label), the passive's
// name, and the inheritable attack's name, each in English.
//
// Both use en-US, the culture the original's sorting and lowercasing assume here.
using System.Globalization;
using System.Text.Json;
using FuzzySharp;
using PalCalc.Model;

static class FuzzyDump
{
    public static void WriteScores(Utf8JsonWriter w, string pairsPath)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        using var pairs = JsonDocument.Parse(File.ReadAllBytes(pairsPath));
        w.WriteStartArray();
        foreach (var pair in pairs.RootElement.EnumerateArray())
        {
            var a = pair[0].GetString()!;
            var b = pair[1].GetString()!;
            w.WriteStartArray();
            w.WriteNumberValue(Fuzz.Ratio(a, b));
            w.WriteNumberValue(Fuzz.PartialRatio(a, b));
            w.WriteNumberValue(Fuzz.TokenSortRatio(a, b));
            w.WriteNumberValue(Fuzz.TokenSetRatio(a, b));
            w.WriteNumberValue(Fuzz.WeightedRatio(a, b));
            w.WriteEndArray();
        }
        w.WriteEndArray();
    }

    public static void WriteSearch(Utf8JsonWriter w, string queriesPath)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        var db = PalDB.LoadEmbedded();
        // PassiveSkillViewModel.All: standard passives with their English name and
        // description, ordered by name.
        var all = db.StandardPassiveSkills
            .Select(p => (
                Passive: p,
                Name: p.LocalizedNames?.GetValueOrElse("en", p.Name) ?? p.InternalName,
                Description: p.LocalizedDescriptions?.GetValueOrElse("en", p.Description) ?? ""
            ))
            .OrderBy(p => p.Name)
            .ToList();

        using var queries = JsonDocument.Parse(File.ReadAllBytes(queriesPath));
        w.WriteStartArray();
        foreach (var query in queries.RootElement.EnumerateArray())
        {
            var searchText = query.GetString()!;
            // PassivesSearchWindow.Matches and DisplayedOptions.
            bool Matches(string text) => text.Contains(searchText, StringComparison.OrdinalIgnoreCase) || Fuzz.WeightedRatio(searchText.ToLower(), text.ToLower()) > 70;
            w.WriteStartArray();
            foreach (var p in all.Where(p => string.IsNullOrEmpty(searchText) || Matches(p.Name) || Matches(p.Description)))
                w.WriteStringValue(p.Passive.InternalName);
            w.WriteEndArray();
        }
        w.WriteEndArray();
    }

    public static void WritePickers(Utf8JsonWriter w, string queriesPath)
    {
        CultureInfo.CurrentCulture = new CultureInfo("en-US");
        var db = PalDB.LoadEmbedded();
        var species = db.Pals
            .Select(p => (p.InternalName, Text: $"{p.LocalizedNames?.GetValueOrElse("en", p.Name) ?? p.Name} (#{p.Id})"))
            .ToList();
        var passives = db.StandardPassiveSkills
            .Select(p => (p.InternalName, Text: p.LocalizedNames?.GetValueOrElse("en", p.Name) ?? p.Name))
            .ToList();
        var attacks = db.ActiveSkills
            .Where(a => a.CanInherit)
            .Select(a => (a.InternalName, Text: a.LocalizedNames?.GetValueOrElse("en", a.Name) ?? a.Name))
            .ToList();

        using var queries = JsonDocument.Parse(File.ReadAllBytes(queriesPath));
        w.WriteStartArray();
        foreach (var query in queries.RootElement.EnumerateArray())
        {
            var q = query.GetString()!;
            // AutoCompleteComboBoxSearchSettings.GetFilter.
            bool Matches(string text) =>
                text.Contains(q, StringComparison.InvariantCultureIgnoreCase) || Fuzz.PartialRatio(q.ToLower(), text.ToLower()) > 80;
            w.WriteStartObject();
            foreach (var (key, list) in new[] { ("species", species), ("passives", passives), ("attacks", attacks) })
            {
                w.WriteStartArray(key);
                foreach (var item in list.Where(i => Matches(i.Text)))
                    w.WriteStringValue(item.InternalName);
                w.WriteEndArray();
            }
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }
}
