using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class FiltersViewModelTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public async Task Defaults_LeaveGuildsUncheckedAndBanFlowerGumossAndGoldChikipiAsWildParents()
    {
        var filters = await LoadedFilters(MultiplayerSave(), checkGuilds: false);

        Assert.HasCount(2, filters.Guilds);
        Assert.AreEqual("Camp", filters.Guilds[0].Label);
        Assert.AreEqual("Other", filters.Guilds[1].Label);
        Assert.IsTrue(filters.Guilds.All(guild => guild.IsChecked == false));
        Assert.IsTrue(filters.Guilds.SelectMany(guild => guild.Players).All(player => !player.IsChecked));
        Assert.AreEqual("Alex", filters.Guilds[0].Players.Single().Label);
        Assert.AreEqual("Blake", filters.Guilds[1].Players.Single().Label);
        // Global Palbox pals stay in even when no guild is checked.
        Assert.HasCount(1, filters.SourcePals);
        Assert.AreEqual("Lifmunk", filters.SourcePals[0].Pal.Name);
        StringAssert.Contains(filters.IncludedSummary, "1 of 5");
        Assert.IsTrue(filters.Containers.All(container => container.IsIncluded));

        foreach (var guild in filters.Guilds)
            guild.IsChecked = true;
        Assert.HasCount(5, filters.SourcePals);
        StringAssert.Contains(filters.IncludedSummary, "5 pals included");

        var flower = filters.WildPals.Pals.Single(option => option.Pal.InternalName == "PlantSlime_Flower");
        var gold = filters.WildPals.Pals.Single(option => option.Pal.InternalName == "ChickenPal_Gold");
        var gumoss = filters.WildPals.Pals.Single(option => option.Pal.InternalName == "PlantSlime");
        Assert.IsFalse(flower.IsAllowed);
        Assert.IsFalse(gold.IsAllowed);
        Assert.IsTrue(gumoss.IsAllowed);
        StringAssert.Contains(flower.Detail, "Flower Gumoss");
        StringAssert.Contains(gold.Detail, "Gold Chikipi");
        Assert.IsFalse(filters.WildPals.AllowedPals.Any(pal => pal.InternalName is "PlantSlime_Flower" or "ChickenPal_Gold"));

        Assert.IsTrue(filters.BredPals.Pals.All(option => option.IsAllowed));
        Assert.HasCount(filters.BredPals.Pals.Count, filters.BredPals.AllowedPals);
        Assert.IsEmpty(filters.BredPals.BannedPals);
    }

    [TestMethod]
    public async Task SinglePlayerSave_StartsUncheckedUntilThePlayerIsChosen()
    {
        var save = MultiplayerSave();
        save = new LoadedSave
        {
            WorldFolder = save.WorldFolder,
            WorldName = save.WorldName,
            LastModified = save.LastModified,
            Players = [save.Players[0]],
            Guilds = save.Guilds,
            Pals = save.Pals.Where(pal => pal.OwnerPlayerId == "p1").ToList(),
            Bases = save.Bases,
            PalContainers = save.PalContainers,
        };
        var filters = await LoadedFilters(save, checkGuilds: false);

        Assert.HasCount(1, filters.Guilds);
        Assert.IsFalse(filters.Guilds[0].IsChecked);
        Assert.IsFalse(filters.Guilds[0].Players.Single().IsChecked);
        Assert.IsEmpty(filters.SourcePals);
        StringAssert.Contains(filters.PlayerHelp, "one player");
    }

    [TestMethod]
    public async Task PlayerFilter_KeepsOnlyThatPlayersPalsAndGuildBases()
    {
        var filters = await LoadedFilters(MultiplayerSave());
        var other = filters.Guilds.Single(guild => guild.Label == "Other");

        other.IsChecked = false;

        // Global Palbox pals stay included even when one guild is unchecked.
        Assert.HasCount(4, filters.SourcePals);
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Lamball"));
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Cattiva"));
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Foxparks"));
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Lifmunk"));
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.Pal.Name == "Pengullet"));
        StringAssert.Contains(filters.IncludedSummary, "4 of 5");
        Assert.IsFalse(other.Players.Single().IsChecked);
        Assert.IsTrue(filters.Guilds.Single(guild => guild.Label == "Camp").IsChecked);
    }

    [TestMethod]
    public async Task GuildCheckbox_ChecksPlayers_AndPartialPlayersMakeTheGuildIndeterminate()
    {
        var save = MultiplayerSave();
        save = new LoadedSave
        {
            WorldFolder = save.WorldFolder,
            WorldName = save.WorldName,
            LastModified = save.LastModified,
            Players =
            [
                save.Players[0],
                save.Players[1],
                new PlayerInstance { Name = "Casey", PlayerId = "p3", PalboxContainerId = "box-p3" },
            ],
            Guilds =
            [
                new GuildInstance { Name = "Camp", Id = "g1", InternalName = "Camp", MemberIds = ["p1", "p3"] },
                save.Guilds[1],
            ],
            Pals =
            [
                .. save.Pals,
                Pal("Daedream", "p3", LocationType.Palbox, "box-p3"),
            ],
            Bases = save.Bases,
            PalContainers = save.PalContainers,
        };
        var filters = await LoadedFilters(save);
        var camp = filters.Guilds.Single(guild => guild.Label == "Camp");
        Assert.HasCount(2, camp.Players);
        Assert.IsTrue(camp.IsChecked);

        camp.IsChecked = false;
        Assert.IsTrue(camp.Players.All(player => !player.IsChecked));
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.Pal.Name is "Lamball" or "Daedream" or "Cattiva" or "Foxparks"));

        camp.IsChecked = true;
        Assert.IsTrue(camp.Players.All(player => player.IsChecked));
        Assert.IsTrue(camp.IsChecked);

        camp.Players.Single(player => player.PlayerId == "p3").IsChecked = false;
        Assert.IsNull(camp.IsChecked);
        Assert.IsTrue(camp.Players.Single(player => player.PlayerId == "p1").IsChecked);
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.Pal.Name == "Daedream"));
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Lamball"));
        // Base pals belong to the guild, so they stay while any Camp player is checked.
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Cattiva"));

        // Avalonia 12.2 toggles a bound indeterminate box to false. The guild
        // still has to check every player, matching a click on the guild name.
        camp.IsChecked = false;
        Assert.IsTrue(camp.IsChecked);
        Assert.IsTrue(camp.Players.All(player => player.IsChecked));
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Daedream"));
    }

    [TestMethod]
    public async Task GuildClick_UnchecksAFullyCheckedGuild_AndChecksAnUncheckedGuild()
    {
        var filters = await LoadedFilters(MultiplayerSave());
        var camp = filters.Guilds.Single(guild => guild.Label == "Camp");
        Assert.IsTrue(camp.IsChecked);

        // Same write Avalonia makes when IsThreeState is false and the box is checked.
        camp.IsChecked = false;
        Assert.IsFalse(camp.IsChecked);
        Assert.IsTrue(camp.Players.All(player => !player.IsChecked));
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.OwnerPlayerId == "p1" && pal.Location.Type != LocationType.GlobalPalStorage));
        StringAssert.Contains(filters.IncludedSummary, "of 5");

        camp.IsChecked = true;
        Assert.IsTrue(camp.IsChecked);
        Assert.IsTrue(camp.Players.All(player => player.IsChecked));
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Lamball"));
    }

    [TestMethod]
    public async Task ContainerToggles_HideBaseCageGlobalAndExpeditionPals()
    {
        var filters = await LoadedFilters(MultiplayerSave());
        var bases = filters.Containers.Single(container => container.Key == "base");
        var cages = filters.Containers.Single(container => container.Key == "cages");
        var gps = filters.Containers.Single(container => container.Key == "gps");
        var expedition = filters.Containers.Single(container => container.Key == "expedition");

        Assert.AreEqual(1, bases.PalCount);
        Assert.AreEqual(1, cages.PalCount);
        Assert.AreEqual(1, gps.PalCount);
        Assert.AreEqual(1, expedition.PalCount);

        bases.IsIncluded = false;
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.Location.Type == LocationType.Base));

        cages.IsIncluded = false;
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.Location.Type == LocationType.ViewingCage));

        gps.IsIncluded = false;
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.Location.Type == LocationType.GlobalPalStorage));

        expedition.IsIncluded = false;
        Assert.IsFalse(filters.SourcePals.Any(pal => pal.IsOnExpedition));
        Assert.HasCount(2, filters.SourcePals);
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Lamball"));
        Assert.IsTrue(filters.SourcePals.Any(pal => pal.Pal.Name == "Pengullet"));
    }

    [TestMethod]
    public void WildAndBredLists_SearchSelectClearAndReset()
    {
        var load = new LoadSaveViewModel(new FakeSaves(), new FakePicker());
        var filters = new FiltersViewModel(load, Db);

        filters.WildPals.Query = "Flower Gumoss";
        Assert.IsNotEmpty(filters.WildPals.FilteredPals);
        Assert.IsTrue(filters.WildPals.FilteredPals.All(option =>
            option.Matches("Flower Gumoss")));
        Assert.IsTrue(filters.WildPals.FilteredPals.Any(option => option.Pal.InternalName == "PlantSlime_Flower"));

        filters.WildPals.ClearCommand.Execute(null);
        Assert.IsEmpty(filters.WildPals.AllowedPals);

        filters.WildPals.SelectAllCommand.Execute(null);
        Assert.HasCount(filters.WildPals.Pals.Count, filters.WildPals.AllowedPals);
        Assert.IsTrue(filters.WildPals.Pals.Single(option => option.Pal.InternalName == "PlantSlime_Flower").IsAllowed);

        filters.WildPals.ResetToDefaultsCommand.Execute(null);
        Assert.IsFalse(filters.WildPals.Pals.Single(option => option.Pal.InternalName == "PlantSlime_Flower").IsAllowed);
        Assert.IsFalse(filters.WildPals.Pals.Single(option => option.Pal.InternalName == "ChickenPal_Gold").IsAllowed);

        filters.BredPals.Query = "Lamball";
        Assert.IsTrue(filters.BredPals.FilteredPals.Any(option => option.Pal.Name == "Lamball"));
        filters.BredPals.ClearCommand.Execute(null);
        Assert.IsEmpty(filters.BredPals.AllowedPals);
        Assert.HasCount(filters.BredPals.Pals.Count, filters.BredPals.BannedPals);

        filters.BredPals.ResetToDefaultsCommand.Execute(null);
        Assert.IsTrue(filters.BredPals.Pals.All(option => option.IsAllowed));
        filters.BredPals.Query = "";
        Assert.HasCount(filters.BredPals.Pals.Count, filters.BredPals.FilteredPals);
    }

    [TestMethod]
    public void SourcePalFilter_MatchesWpfPlayerAndContainerRules()
    {
        var save = MultiplayerSave();
        var all = SourcePalFilter.Apply(save, new SourceFilterSelection());
        Assert.HasCount(5, all);

        var alex = SourcePalFilter.Apply(save, new SourceFilterSelection
        {
            IncludeAllPlayers = false,
            SelectedPlayerIds = ["p1"],
            FullySelectedGuildIds = ["g1"],
        });
        Assert.HasCount(4, alex);
        Assert.IsFalse(alex.Any(pal => pal.OwnerPlayerId == "p2" && pal.Location.Type != LocationType.GlobalPalStorage));

        var noBase = SourcePalFilter.Apply(save, new SourceFilterSelection { IncludeBasePals = false });
        Assert.IsFalse(noBase.Any(pal => pal.Location.Type == LocationType.Base));

        var noGps = SourcePalFilter.Apply(save, new SourceFilterSelection { IncludeGlobalStoragePals = false });
        Assert.IsFalse(noGps.Any(pal => pal.Location.Type == LocationType.GlobalPalStorage));
    }

    private static async Task<FiltersViewModel> LoadedFilters(LoadedSave save, bool checkGuilds = true)
    {
        var saves = new FakeSaves { Result = save };
        var load = new LoadSaveViewModel(saves, new FakePicker());
        var filters = new FiltersViewModel(load, Db);
        load.AttachFilters(filters);
        load.SavePath = "/saves/user/world";
        await load.LoadCommand.ExecuteAsync(null);
        // Most filter tests still want every player included, the same way a
        // user would after checking the guilds on a freshly loaded save.
        if (checkGuilds)
        {
            foreach (var guild in filters.Guilds)
                guild.IsChecked = true;
        }

        return filters;
    }

    private static LoadedSave MultiplayerSave()
    {
        var alexBase = new BaseInstance
        {
            Id = "base-alex",
            OwnerGuildId = "g1",
            Container = new BasePalContainer { Id = "base-alex-box", BaseId = "base-alex" },
            ViewingCages = [new ViewingCageContainer { Id = "cage-alex", BaseId = "base-alex" }],
        };

        return new LoadedSave
        {
            WorldFolder = "/saves/user/world",
            WorldName = "Shared World",
            LastModified = new DateTime(2026, 12, 1),
            Players =
            [
                new PlayerInstance { Name = "Blake", PlayerId = "p2", PalboxContainerId = "box-p2" },
                new PlayerInstance { Name = "Alex", PlayerId = "p1", PalboxContainerId = "box-p1" },
            ],
            Guilds =
            [
                new GuildInstance { Name = "Camp", Id = "g1", InternalName = "Camp", MemberIds = ["p1"] },
                new GuildInstance { Name = "Other", Id = "g2", InternalName = "Other", MemberIds = ["p2"] },
            ],
            Bases = [alexBase],
            PalContainers =
            [
                alexBase.Container,
                alexBase.ViewingCages[0],
            ],
            Pals =
            [
                Pal("Lamball", "p1", LocationType.Palbox, "box-p1"),
                Pal("Cattiva", "p1", LocationType.Base, "base-alex-box"),
                Pal("Foxparks", "p1", LocationType.ViewingCage, "cage-alex", expedition: true),
                Pal("Pengullet", "p2", LocationType.Palbox, "box-p2"),
                Pal("Lifmunk", "p2", LocationType.GlobalPalStorage, "gps"),
            ],
        };
    }

    private static PalInstance Pal(
        string species,
        string owner,
        LocationType where,
        string containerId,
        bool expedition = false) => new()
    {
        Pal = new Pal { Name = species, InternalName = species },
        OwnerPlayerId = owner,
        Gender = PalGender.FEMALE,
        Level = 1,
        PassiveSkills = [],
        Location = new PalLocation { Type = where, ContainerId = containerId, Index = 0 },
        IsOnExpedition = expedition,
        ActiveSkills = [],
        EquippedActiveSkills = [],
    };

    private sealed class FakeSaves : ISaveLoadService
    {
        public LoadedSave? Result { get; set; }

        public LoadedSave Load(string path) => Result ?? throw new InvalidOperationException("Fake save was not set.");
    }

    private sealed class FakePicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }
}
