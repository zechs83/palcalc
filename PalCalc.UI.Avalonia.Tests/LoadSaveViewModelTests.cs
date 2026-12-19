using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class LoadSaveViewModelTests
{
    [TestMethod]
    public void GameSettings_StartsCollapsed()
    {
        var vm = NewViewModel(new FakeSaveLoadService());

        Assert.IsFalse(vm.GameSettingsExpanded);
    }

    [TestMethod]
    public void CanLoad_RequiresAPathAndAFreeWindow()
    {
        var vm = NewViewModel(new FakeSaveLoadService());

        Assert.IsFalse(vm.LoadCommand.CanExecute(null));

        vm.SavePath = "   ";
        Assert.IsFalse(vm.LoadCommand.CanExecute(null));

        vm.SavePath = "/saves/world";
        Assert.IsTrue(vm.LoadCommand.CanExecute(null));
    }

    [TestMethod]
    public async Task Load_ShowsSummaryAndPals()
    {
        var saves = new FakeSaveLoadService { Result = Sample() };
        var vm = NewViewModel(saves);
        vm.SavePath = "/saves/user/world";

        await vm.LoadCommand.ExecuteAsync(null);

        Assert.IsFalse(vm.IsLoading);
        Assert.IsFalse(vm.HasError);
        Assert.IsTrue(vm.HasSave);
        Assert.AreEqual("My World", vm.WorldName);
        Assert.AreEqual("My World (Day 10)", vm.SavePanelLabel);
        Assert.AreEqual("/saves/user/world", vm.WorldFolder);
        Assert.AreEqual("Host Alex, level 42 · Day 10", vm.DetailLine);
        Assert.AreEqual("2 pals · 2 players · 1 guild", vm.CountsLine);
        StringAssert.Contains(vm.PlayersLine, "Alex");
        StringAssert.Contains(vm.PlayersLine, "Blake");
        StringAssert.Contains(vm.GuildsLine, "Camp");
        Assert.DoesNotContain("No Guild", vm.GuildsLine, StringComparison.Ordinal);
        Assert.HasCount(2, vm.FilteredPals);
        Assert.AreEqual("Cattiva", vm.FilteredPals[0].Species);
        Assert.AreEqual("Male", vm.FilteredPals[0].Gender);
        Assert.AreEqual("—", vm.FilteredPals[0].Nickname);
        Assert.AreEqual(20, vm.FilteredPals[0].Attack);
        Assert.AreEqual("Lamball", vm.FilteredPals[1].Species);
        Assert.AreEqual("Swift", vm.FilteredPals[1].Passives);
        StringAssert.Contains(vm.FilteredPals[1].Location, "Palbox");
        Assert.AreEqual("—", vm.FilteredPals[0].Owner);
        Assert.AreEqual("—", vm.FilteredPals[1].Owner);
    }

    [TestMethod]
    public async Task LoadSave_ShowsEveryPalWithOwner_WhileFiltersStillLimitSolverInputs()
    {
        var db = PalDB.LoadEmbedded();
        var saves = new FakeSaveLoadService { Result = OwnedSample() };
        var vm = NewViewModel(saves);
        var filters = new FiltersViewModel(vm, db);
        vm.AttachFilters(filters);
        vm.SavePath = "/saves/user/world";
        await vm.LoadCommand.ExecuteAsync(null);

        Assert.AreEqual("My World", vm.SavePanelLabel);
        Assert.HasCount(2, vm.FilteredPals);
        Assert.AreEqual("Alex", vm.FilteredPals.Single(row => row.Species == "Lamball").Owner);
        Assert.AreEqual("Camp", vm.FilteredPals.Single(row => row.Species == "Cattiva").Owner);
        Assert.IsEmpty(filters.SourcePals);
        StringAssert.Contains(filters.IncludedSummary, "0 of 2");
        Assert.AreEqual("2 pals", vm.ListStatus);

        filters.Guilds.Single(guild => guild.Label == "Camp").IsChecked = true;
        Assert.HasCount(2, filters.SourcePals);
        StringAssert.Contains(filters.IncludedSummary, "2 pals included");

        filters.Guilds.Single(guild => guild.Label == "Camp").IsChecked = false;

        // Load save keeps the full list. Filters is what drops those pals from the solver.
        Assert.HasCount(2, vm.FilteredPals);
        Assert.AreEqual("Alex", vm.FilteredPals.Single(row => row.Species == "Lamball").Owner);
        Assert.AreEqual("Camp", vm.FilteredPals.Single(row => row.Species == "Cattiva").Owner);
        Assert.AreEqual("2 pals", vm.ListStatus);
        Assert.IsEmpty(filters.SourcePals);
        StringAssert.Contains(filters.IncludedSummary, "0 of 2");
    }

    [TestMethod]
    public async Task Load_Failure_ClearsAPreviousSaveAndShowsTheMessage()
    {
        var saves = new FakeSaveLoadService { Result = Sample() };
        var vm = NewViewModel(saves);
        vm.SavePath = "/saves/user/world";
        await vm.LoadCommand.ExecuteAsync(null);

        saves.Error = new SaveLoadException("That folder doesn't look like a Palworld save.");
        await vm.LoadCommand.ExecuteAsync(null);

        Assert.AreEqual("", vm.SavePanelLabel);
        Assert.IsFalse(vm.HasSave);
        Assert.IsEmpty(vm.FilteredPals);
        Assert.AreEqual("That folder doesn't look like a Palworld save.", vm.ErrorMessage);
        Assert.IsTrue(vm.HasError);
    }

    [TestMethod]
    public async Task Load_Success_ClearsThePreviousError()
    {
        var saves = new FakeSaveLoadService { Error = new SaveLoadException("Couldn't find \"/missing\".") };
        var vm = NewViewModel(saves);
        vm.SavePath = "/missing";
        await vm.LoadCommand.ExecuteAsync(null);

        saves.Error = null;
        saves.Result = Sample();
        vm.SavePath = "/saves/user/world";
        await vm.LoadCommand.ExecuteAsync(null);

        Assert.IsFalse(vm.HasError);
        Assert.IsTrue(vm.HasSave);
    }

    [TestMethod]
    public async Task Filter_NarrowsTheList()
    {
        var vm = NewViewModel(new FakeSaveLoadService { Result = Sample() });
        vm.SavePath = "/saves/user/world";
        await vm.LoadCommand.ExecuteAsync(null);

        vm.SearchText = "male";
        Assert.HasCount(1, vm.FilteredPals);
        Assert.AreEqual("Cattiva", vm.FilteredPals[0].Species);
        Assert.AreEqual("Showing 1 of 2 pals", vm.ListStatus);

        vm.SearchText = "swift";
        Assert.AreEqual("Lamball", vm.FilteredPals[0].Species);

        vm.SearchText = "zzz";
        Assert.IsEmpty(vm.FilteredPals);
        Assert.AreEqual("No pals match that filter.", vm.ListStatus);

        vm.SearchText = "";
        Assert.HasCount(2, vm.FilteredPals);
        Assert.AreEqual("2 pals", vm.ListStatus);
    }

    [TestMethod]
    public async Task Load_StaysLoadingUntilTheReadFinishes()
    {
        var entered = new ManualResetEventSlim(false);
        var release = new ManualResetEventSlim(false);
        var saves = new FakeSaveLoadService
        {
            Handler = _ =>
            {
                entered.Set();
                release.Wait();
                return Sample();
            }
        };
        var vm = NewViewModel(saves);
        vm.SavePath = "/saves/user/world";

        var task = vm.LoadCommand.ExecuteAsync(null);
        Assert.IsTrue(entered.Wait(TimeSpan.FromSeconds(5)), "Load did not start.");
        Assert.IsTrue(vm.IsLoading);
        Assert.IsFalse(vm.LoadCommand.CanExecute(null));
        Assert.IsFalse(vm.BrowseCommand.CanExecute(null));

        release.Set();
        await task;

        Assert.IsFalse(vm.IsLoading);
        Assert.IsTrue(vm.HasSave);
        Assert.IsTrue(vm.LoadCommand.CanExecute(null));
    }

    [TestMethod]
    public async Task PalboxTabSize_RenumbersLocations()
    {
        var saves = new FakeSaveLoadService
        {
            Result = new LoadedSave
            {
                WorldFolder = "/saves/user/world",
                WorldName = "My World",
                LastModified = new DateTime(2026, 12, 1),
                Players = [],
                Guilds = [],
                Pals =
                [
                    Pal("Lamball", null, PalGender.FEMALE, 1, "Swift", 1, 1, 1, LocationType.Palbox, 8),
                    Pal("Cattiva", null, PalGender.MALE, 1, "Nightwing", 1, 1, 1, LocationType.PlayerParty),
                ],
            },
        };
        var vm = NewViewModel(saves);
        vm.SavePath = "/saves/user/world";
        await vm.LoadCommand.ExecuteAsync(null);

        var lamball = vm.FilteredPals.Single(row => row.Species == "Lamball");
        var cattiva = vm.FilteredPals.Single(row => row.Species == "Cattiva");
        // Index 8 on the default 6×5 tab is column 3, row 2. A 4×2 tab moves it to tab 2.
        Assert.AreEqual("Palbox (Tab 1 at (3,2))", lamball.Location);
        Assert.AreEqual("PlayerParty (Slot #1)", cattiva.Location);

        vm.GameSettings.PalboxTabWidthText = "4";
        vm.GameSettings.PalboxTabHeightText = "2";

        Assert.AreEqual("Palbox (Tab 2 at (1,1))", lamball.Location);
        Assert.AreEqual("PlayerParty (Slot #1)", cattiva.Location);
    }

    [TestMethod]
    public async Task Browse_LevelSav_StoresTheParentFolderAndLoadsIt()
    {
        var picker = new FakeSaveFilePicker { NextPath = "/saves/user/world/Level.sav" };
        string? seen = null;
        var saves = new FakeSaveLoadService
        {
            Handler = path =>
            {
                seen = path;
                return Sample();
            },
        };
        var vm = new LoadSaveViewModel(saves, picker);

        await vm.BrowseCommand.ExecuteAsync(null);

        Assert.AreEqual("/saves/user/world", vm.SavePath);
        Assert.AreEqual("/saves/user/world", seen);
        Assert.IsFalse(vm.HasError);
        Assert.IsTrue(vm.HasSave);
    }

    [TestMethod]
    public async Task Browse_QuotedLevelSav_StoresTheParentFolder()
    {
        var picker = new FakeSaveFilePicker { NextPath = "  \"/saves/user/world/Level.sav\"  " };
        var vm = new LoadSaveViewModel(new FakeSaveLoadService(), picker);

        await vm.BrowseCommand.ExecuteAsync(null);

        Assert.AreEqual("/saves/user/world", vm.SavePath);
    }

    [TestMethod]
    public async Task Browse_Cancel_LeavesThePathAlone()
    {
        var vm = new LoadSaveViewModel(new FakeSaveLoadService(), new FakeSaveFilePicker());
        vm.SavePath = "/already/there";

        await vm.BrowseCommand.ExecuteAsync(null);

        Assert.AreEqual("/already/there", vm.SavePath);
    }

    [TestMethod]
    public async Task Browse_PickerError_IsShown()
    {
        var picker = new FakeSaveFilePicker { Error = new SaveLoadException("Paste the save path instead.") };
        var vm = new LoadSaveViewModel(new FakeSaveLoadService(), picker);

        await vm.BrowseCommand.ExecuteAsync(null);

        Assert.AreEqual("Paste the save path instead.", vm.ErrorMessage);
    }

    [TestMethod]
    public async Task Load_LevelSavPath_IsNormalizedBeforeTheRead()
    {
        string? seen = null;
        var saves = new FakeSaveLoadService
        {
            Handler = path =>
            {
                seen = path;
                return Sample();
            },
        };
        var vm = NewViewModel(saves);
        vm.SavePath = "  \"/saves/user/world/Level.sav\"  ";

        await vm.LoadCommand.ExecuteAsync(null);

        Assert.AreEqual("/saves/user/world", seen);
        Assert.AreEqual("/saves/user/world", vm.SavePath);
        Assert.IsTrue(vm.HasSave);
    }

    [TestMethod]
    public async Task Load_FileInsideTheSaveFolder_IsNormalizedBeforeTheRead()
    {
        using var tree = new TempSaveTree();
        var world = tree.DirectoryAt("world");
        tree.Touch(world, "Level.sav");
        var player = tree.Touch(tree.DirectoryAt("world", "Players"), "000.sav");
        string? seen = null;
        var saves = new FakeSaveLoadService
        {
            Handler = path =>
            {
                seen = path;
                return Sample();
            },
        };
        var vm = NewViewModel(saves);
        vm.SavePath = " \"" + player + "\" ";

        await vm.LoadCommand.ExecuteAsync(null);

        Assert.AreEqual(Path.GetFullPath(world), seen);
        Assert.AreEqual(Path.GetFullPath(world), vm.SavePath);
        Assert.IsTrue(vm.HasSave);
    }

    [TestMethod]
    public async Task Load_FolderPath_KeepsTheFolder()
    {
        string? seen = null;
        var saves = new FakeSaveLoadService
        {
            Handler = path =>
            {
                seen = path;
                return Sample();
            },
        };
        var vm = NewViewModel(saves);
        vm.SavePath = "  \"/saves/user/world\"  ";

        await vm.LoadCommand.ExecuteAsync(null);

        Assert.AreEqual("/saves/user/world", seen);
        Assert.AreEqual("/saves/user/world", vm.SavePath);
    }

    private static LoadSaveViewModel NewViewModel(FakeSaveLoadService saves) =>
        new(saves, new FakeSaveFilePicker());

    private static LoadedSave OwnedSample() => new()
    {
        WorldFolder = "/saves/user/world",
        WorldName = "My World",
        LastModified = new DateTime(2026, 12, 1),
        Players =
        [
            new PlayerInstance { Name = "Alex", PlayerId = "p1" },
        ],
        Guilds =
        [
            new GuildInstance { Name = "Camp", Id = "g1", InternalName = "Camp", MemberIds = ["p1"] },
        ],
        Bases =
        [
            new BaseInstance
            {
                Id = "base-1",
                OwnerGuildId = "g1",
                Container = new BasePalContainer { Id = "base-box", BaseId = "base-1" },
                ViewingCages = [],
            },
        ],
        Pals =
        [
            new PalInstance
            {
                Pal = new Pal { Name = "Lamball" },
                OwnerPlayerId = "p1",
                Gender = PalGender.FEMALE,
                Level = 1,
                PassiveSkills = [],
                Location = new PalLocation { Type = LocationType.Palbox, ContainerId = "box-p1", Index = 0 },
            },
            new PalInstance
            {
                Pal = new Pal { Name = "Cattiva" },
                OwnerPlayerId = "p1",
                Gender = PalGender.MALE,
                Level = 1,
                PassiveSkills = [],
                Location = new PalLocation { Type = LocationType.Base, ContainerId = "base-box", Index = 0 },
            },
        ],
    };

    private static LoadedSave Sample() => new()
    {
        WorldFolder = "/saves/user/world",
        WorldName = "My World",
        HostPlayerName = "Alex",
        HostPlayerLevel = 42,
        InGameDay = 10,
        IsServerSave = false,
        LastModified = new DateTime(2026, 12, 1, 8, 30, 0),
        Players =
        [
            new PlayerInstance { Name = "Blake", PlayerId = "p2" },
            new PlayerInstance { Name = "Alex", PlayerId = "p1" },
        ],
        Guilds =
        [
            new GuildInstance { Name = "Camp", Id = "g1", InternalName = "Camp", MemberIds = ["p1"] },
            new GuildInstance { Name = "(No Guild) (!)", Id = "__UNKNOWN_ID__", InternalName = "__NO_GUILD__", MemberIds = ["p2"] },
        ],
        Pals =
        [
            Pal("Lamball", "Fluff", PalGender.FEMALE, 12, "Swift", 80, 70, 60, LocationType.Palbox),
            Pal("Cattiva", null, PalGender.MALE, 5, "Nightwing", 10, 20, 30, LocationType.PlayerParty),
        ],
    };

    private static PalInstance Pal(
        string species,
        string? nickname,
        PalGender gender,
        int level,
        string passive,
        int hp,
        int attack,
        int defense,
        LocationType where,
        int index = 0) => new()
    {
        Pal = new Pal { Name = species },
        NickName = nickname,
        Gender = gender,
        Level = level,
        PassiveSkills = [new PassiveSkill(passive, passive, 1)],
        IV_HP = hp,
        IV_Shot = attack,
        IV_Defense = defense,
        Location = new PalLocation { Type = where, Index = index },
    };

    private sealed class FakeSaveLoadService : ISaveLoadService
    {
        public LoadedSave? Result { get; set; }
        public Exception? Error { get; set; }
        public Func<string, LoadedSave>? Handler { get; set; }

        public LoadedSave Load(string path)
        {
            if (Handler is not null)
                return Handler(path);
            if (Error is not null)
                throw Error;
            return Result ?? throw new InvalidOperationException("Fake save was not set.");
        }
    }

    private sealed class FakeSaveFilePicker : ISaveFilePicker
    {
        public string? NextPath { get; set; }
        public Exception? Error { get; set; }

        public Task<string?> PickSaveFileAsync()
        {
            if (Error is not null)
                return Task.FromException<string?>(Error);
            return Task.FromResult(NextPath);
        }
    }
}
