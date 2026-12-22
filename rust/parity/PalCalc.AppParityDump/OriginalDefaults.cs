// The comparison tests check Rusty PalCalc against the Avalonia view models. Those
// view models still open with the Avalonia numbers and with every player unchecked.
// This file puts a fresh dump window on the original PalCalc defaults instead, so
// the click and typing scripts still line up with the Rust screens. The Avalonia
// app itself is not changed.
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

static class OriginalDefaults
{
    /// Breeding steps 10, wild pals 1, and input irrelevant passives 3.
    /// A saved settings file still overwrites these afterwards.
    /// Max days stays at Avalonia's 7 unless <see cref="BlankDaysBox"/> is called:
    /// Avalonia's Next button treats a blank days box as invalid, and these dumps
    /// do not show that box.
    public static void ApplySolver(MainWindowViewModel window)
    {
        var solver = window.Solve.Settings;
        solver.MaxBreedingStepsText = "10";
        solver.MaxWildPalsText = "1";
        solver.MaxInputIrrelevantPassivesText = "3";
    }

    /// The opening Max days box is blank. Only the settings and Solve dumps need
    /// this: settings writes the box text, and Solve treats blank as valid.
    public static void BlankDaysBox(MainWindowViewModel window) =>
        window.Solve.Settings.MaxEffortDaysText = "";

    /// A world with no saved player checks starts with every player on. The checks
    /// are not written into the remembered list: loading a save does not count as
    /// the user clicking a box.
    public static void CheckFreshPlayers(MainWindowViewModel window)
    {
        var save = window.LoadSave.CurrentSave;
        if (save is null)
            return;

        var folder = save.WorldFolder;
        if (!string.IsNullOrWhiteSpace(folder)
            && window.Filters.PlayersByWorld.Any(item =>
                SaveLocator.PathComparer.Equals(item.WorldFolder, folder)))
        {
            return;
        }

        var before = window.Filters.PlayersByWorld.ToList();
        foreach (var guild in window.Filters.Guilds)
        {
            foreach (var player in guild.Players)
                player.IsChecked = true;
        }
        // Checking a player remembers it. Put the remembered list back; the tree
        // stays checked because RestorePlayersByWorld only rebuilds when nothing
        // is checked.
        window.Filters.RestorePlayersByWorld(before);
    }

    /// Avalonia refuses a blank Max days box. While that box is blank, read the
    /// other boxes as if days were 1, then treat a success as no day limit.
    public static bool BlankDays(MainWindowViewModel window) =>
        string.IsNullOrWhiteSpace(window.Solve.Settings.MaxEffortDaysText);
}
