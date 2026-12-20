using PalCalc.Model;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class PortableSettingsStoreTests
{
    [TestMethod]
    public void DefaultDataFolder_IsBesideTheApp()
    {
        var folder = PortableSettingsStore.DefaultDataFolder("/opt/palcalc", appImagePath: null);

        Assert.AreEqual(Path.Combine("/opt/palcalc", "data"), folder);
    }

    [TestMethod]
    public void DefaultDataFolder_UsesTheAppImageFolder_WhenRunningFromAnAppImage()
    {
        var folder = PortableSettingsStore.DefaultDataFolder("/tmp/.mount_PalCalc/usr/bin", "/home/me/Apps/PalCalc.AppImage");

        Assert.AreEqual(Path.Combine("/home/me/Apps", "data"), folder);
    }

    [TestMethod]
    public void DefaultDataFolder_NeverPointsAtTheUserConfigFolder()
    {
        var folder = PortableSettingsStore.DefaultDataFolder();
        var config = Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), ".config");

        Assert.IsFalse(folder.StartsWith(config, StringComparison.Ordinal), folder);
        Assert.AreEqual(Path.Combine(AppContext.BaseDirectory, "data"), folder);
    }

    [TestMethod]
    public void Settings_RoundTripThroughTheFile()
    {
        using var tree = new TempSaveTree();
        var store = new PortableSettingsStore(Path.Combine(tree.Root, "data"));
        var settings = new PortableSettings
        {
            LastSavePath = "/saves/world",
            RecentSaves = [new RecentSaveEntry { Path = "/saves/world", Label = "Home (Day 3)", LastOpenedUtc = new DateTime(2026, 12, 1, 0, 0, 0, DateTimeKind.Utc) }],
            Solver = new SolverSettingsState { MaxBreedingSteps = "9", AllowSpecialCakesForPassives = true },
            Filters = new FiltersState
            {
                Containers = new Dictionary<string, bool> { ["party"] = false },
                PlayersByWorld = [new WorldPlayerSelection { WorldFolder = "/saves/world", PlayerIds = ["p1"] }],
            },
        };

        store.SaveSettings(settings);
        var read = new PortableSettingsStore(Path.Combine(tree.Root, "data")).LoadSettings();

        Assert.IsTrue(File.Exists(Path.Combine(tree.Root, "data", "settings.json")));
        Assert.AreEqual("/saves/world", read.LastSavePath);
        Assert.AreEqual("Home (Day 3)", read.RecentSaves.Single().Label);
        Assert.AreEqual("9", read.Solver?.MaxBreedingSteps);
        Assert.IsTrue(read.Solver?.AllowSpecialCakesForPassives);
        Assert.IsFalse(read.Filters!.Containers["party"]);
        CollectionAssert.AreEqual(new[] { "p1" }, read.Filters.PlayersByWorld.Single().PlayerIds);
        Assert.AreEqual("", store.Notice);
        Assert.IsFalse(File.Exists(Path.Combine(tree.Root, "data", "settings.json.tmp")));
    }

    [TestMethod]
    public void Targets_RoundTripThroughTheFile()
    {
        using var tree = new TempSaveTree();
        var store = new PortableSettingsStore(tree.Root);
        store.SaveTargets(new TargetPalsFile
        {
            Targets = [new TargetPalRecord { Id = "a", Species = "SheepBall", Gender = "FEMALE", RequiredPassives = ["Swift"], IvHp = 80 }],
        });

        var record = new PortableSettingsStore(tree.Root).LoadTargets().Targets.Single();

        Assert.IsTrue(File.Exists(Path.Combine(tree.Root, "targets.json")));
        Assert.AreEqual("SheepBall", record.Species);
        Assert.AreEqual("FEMALE", record.Gender);
        CollectionAssert.AreEqual(new[] { "Swift" }, record.RequiredPassives);
        Assert.AreEqual(80, record.IvHp);
    }

    [TestMethod]
    public void MissingFile_GivesDefaults_WithoutANotice()
    {
        using var tree = new TempSaveTree();
        var store = new PortableSettingsStore(Path.Combine(tree.Root, "nothing-here"));

        var settings = store.LoadSettings();
        var targets = store.LoadTargets();

        Assert.IsNull(settings.LastSavePath);
        Assert.IsEmpty(settings.RecentSaves);
        Assert.IsEmpty(targets.Targets);
        Assert.AreEqual("", store.Notice);
    }

    [TestMethod]
    public void CorruptSettings_FallBackToDefaults_AndKeepACopy()
    {
        using var tree = new TempSaveTree();
        File.WriteAllText(Path.Combine(tree.Root, "settings.json"), "{ this is not json");
        var store = new PortableSettingsStore(tree.Root);

        var settings = store.LoadSettings();

        Assert.IsNull(settings.Solver);
        Assert.IsTrue(File.Exists(Path.Combine(tree.Root, "settings.bad.json")));
        StringAssert.Contains(store.Notice, "settings.json couldn't be read");
    }

    [TestMethod]
    public void UnwritableFolder_KeepsWorking_AndSaysWhy()
    {
        using var tree = new TempSaveTree();
        // A file where the data folder should be makes CreateDirectory fail on every OS.
        var blocked = tree.Touch(tree.Root, "data");
        var store = new PortableSettingsStore(blocked);

        store.SaveSettings(new PortableSettings { LastSavePath = "/saves/world" });

        StringAssert.Contains(store.Notice, "can't be saved");
        StringAssert.Contains(store.Notice, blocked);
    }
}

[TestClass]
public class RecentSaveListTests
{
    [TestMethod]
    public void Add_PutsTheNewestFirst_AndDropsTheOlderCopy()
    {
        var older = new List<RecentSaveEntry>
        {
            new() { Path = "/a", Label = "A" },
            new() { Path = "/b", Label = "B old" },
        };

        var list = RecentSaveList.Add(older, new RecentSaveEntry { Path = "/b", Label = "B new" });

        CollectionAssert.AreEqual(new[] { "B new", "A" }, list.Select(entry => entry.Label).ToArray());
    }

    [TestMethod]
    public void Add_KeepsTheListShort()
    {
        var list = new List<RecentSaveEntry>();
        for (var i = 0; i < RecentSaveList.MaxEntries + 4; i++)
            list = RecentSaveList.Add(list, new RecentSaveEntry { Path = "/save" + i });

        Assert.HasCount(RecentSaveList.MaxEntries, list);
        Assert.AreEqual("/save" + (RecentSaveList.MaxEntries + 3), list[0].Path);
    }
}

[TestClass]
public class SaveLocatorTests
{
    private static readonly string[] ProtonTail =
        ["steamapps", "compatdata", "1623730", "pfx", "drive_c", "users", "steamuser", "AppData", "Local", "Pal", "Saved", "SaveGames"];

    [TestMethod]
    public void FindsAProtonSave_InTheDefaultSteamFolder()
    {
        using var tree = new TempSaveTree();
        var home = tree.DirectoryAt("home");
        var world = tree.DirectoryAt(["home", ".local", "share", "Steam", .. ProtonTail, "76561198000000000", "ABCDEF0123"]);
        tree.Touch(world, "Level.sav");
        // A user folder with no world in it, and a loose file, are ignored.
        tree.DirectoryAt(["home", ".local", "share", "Steam", .. ProtonTail, "76561198000000000", "NotAWorld"]);

        var found = SaveLocator.FindAll(SaveLocator.SaveGamesRoots(home, localAppData: null));

        Assert.HasCount(1, found);
        Assert.AreEqual(Path.GetFullPath(world), found[0].WorldFolder);
        // No readable LevelMeta.sav, so the label falls back to the folder name.
        Assert.AreEqual("ABCDEF0123", found[0].Label);
    }

    [TestMethod]
    public void FindsAProtonSave_InAnotherSteamLibrary()
    {
        using var tree = new TempSaveTree();
        var home = tree.DirectoryAt("home");
        var steamapps = tree.DirectoryAt("home", ".local", "share", "Steam", "steamapps");
        var library = tree.DirectoryAt("games", "SteamLibrary");
        File.WriteAllText(
            Path.Combine(steamapps, "libraryfolders.vdf"),
            "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"" + library.Replace("\\", "\\\\") + "\"\n\t}\n}\n");
        var world = tree.DirectoryAt([library, .. ProtonTail, "user", "world1"]);
        tree.Touch(world, "Level.sav");

        var found = SaveLocator.FindAll(SaveLocator.SaveGamesRoots(home, localAppData: null));

        Assert.AreEqual(Path.GetFullPath(world), found.Single().WorldFolder);
    }

    [TestMethod]
    public void FindsAFlatpakSteamSave()
    {
        using var tree = new TempSaveTree();
        var home = tree.DirectoryAt("home");
        var world = tree.DirectoryAt(["home", ".var", "app", "com.valvesoftware.Steam", ".local", "share", "Steam", .. ProtonTail, "user", "world"]);
        tree.Touch(world, "Level.sav");

        var found = SaveLocator.FindAll(SaveLocator.SaveGamesRoots(home, localAppData: null));

        Assert.AreEqual(Path.GetFullPath(world), found.Single().WorldFolder);
    }

    [TestMethod]
    public void FindsAWindowsSteamSave_InLocalAppData()
    {
        using var tree = new TempSaveTree();
        var localAppData = tree.DirectoryAt("LocalAppData");
        var world = tree.DirectoryAt("LocalAppData", "Pal", "Saved", "SaveGames", "76561198000000000", "World");
        tree.Touch(world, "Level.sav");

        var found = SaveLocator.FindAll(SaveLocator.SaveGamesRoots(home: "", localAppData));

        Assert.AreEqual(Path.GetFullPath(world), found.Single().WorldFolder);
    }

    [TestMethod]
    public void NothingInstalled_FindsNothing()
    {
        using var tree = new TempSaveTree();

        var found = SaveLocator.FindAll(SaveLocator.SaveGamesRoots(tree.DirectoryAt("home"), localAppData: null));

        Assert.IsEmpty(found);
    }

    [TestMethod]
    public void ParseLibraryFolders_ReadsEveryPath_AndUnescapesBackslashes()
    {
        const string vdf = """
            "libraryfolders"
            {
                "0"
                {
                    "path"      "/home/me/.local/share/Steam"
                    "label"     ""
                }
                "1"
                {
                    "path"      "D:\\SteamLibrary"
                }
            }
            """;

        var paths = SaveLocator.ParseLibraryFolders(vdf);

        CollectionAssert.AreEqual(new[] { "/home/me/.local/share/Steam", "D:\\SteamLibrary" }, paths.ToArray());
    }
}

[TestClass]
public class LoadSaveRememberedTests
{
    [TestMethod]
    public void RestoreRemembered_FillsTheBoxAndTheDropdown_WithoutLoading()
    {
        var saves = new CountingSaves();
        var vm = new LoadSaveViewModel(saves, new NoPicker());

        vm.RestoreRemembered("/saves/world", [new RecentSaveEntry { Path = "/saves/world", Label = "Home (Day 4)" }]);

        Assert.AreEqual("/saves/world", vm.SavePath);
        Assert.AreEqual("Home (Day 4)", vm.SelectedSaveChoice?.Label);
        Assert.AreEqual(0, saves.Loads);
        Assert.AreEqual("Load", vm.LoadButtonLabel);
    }

    [TestMethod]
    public async Task DetectSaves_AddsSteamSaves_AndFillsAnEmptyBox()
    {
        var vm = new LoadSaveViewModel(
            new CountingSaves(),
            new NoPicker(),
            () => [new DetectedSave("/steam/world", "Steam World (Day 9)", new DateTime(2026, 12, 1))]);

        await vm.DetectSavesAsync();

        Assert.AreEqual("/steam/world", vm.SavePath);
        Assert.AreEqual("Steam World (Day 9)", vm.SaveChoices.Single().Label);
        Assert.AreEqual("Steam save", vm.SaveChoices.Single().Source);
    }

    [TestMethod]
    public async Task DetectSaves_KeepsARememberedPath()
    {
        var vm = new LoadSaveViewModel(
            new CountingSaves(),
            new NoPicker(),
            () => [new DetectedSave("/steam/world", "Steam World", DateTime.MinValue)]);
        vm.RestoreRemembered("/saves/mine", [new RecentSaveEntry { Path = "/saves/mine", Label = "Mine" }]);

        await vm.DetectSavesAsync();

        Assert.AreEqual("/saves/mine", vm.SavePath);
        CollectionAssert.AreEqual(new[] { "Mine", "Steam World" }, vm.SaveChoices.Select(choice => choice.Label).ToArray());
    }

    [TestMethod]
    public async Task ChoosingASave_LoadsIt_AndTheButtonSaysReload()
    {
        var saves = new CountingSaves();
        var vm = new LoadSaveViewModel(
            saves,
            new NoPicker(),
            () => [new DetectedSave("/saves/world", "World", DateTime.MinValue)]);
        await vm.DetectSavesAsync();
        // The detected world was put in the box but not loaded.
        Assert.AreEqual(0, saves.Loads);

        vm.SelectedSaveChoice = null;
        vm.SelectedSaveChoice = vm.SaveChoices.Single();
        await WaitFor(() => vm.HasSave);

        Assert.AreEqual(1, saves.Loads);
        Assert.AreEqual("Reload", vm.LoadButtonLabel);
        Assert.AreEqual("World (Day 12)", vm.RecentSaves.Single().Label);
    }

    [TestMethod]
    public async Task Reload_ReadsTheSameSaveAgain()
    {
        var saves = new CountingSaves();
        var vm = new LoadSaveViewModel(saves, new NoPicker());
        var remembered = 0;
        vm.RememberedSavesChanged += (_, _) => remembered++;
        vm.SavePath = "/saves/world";
        await vm.LoadCommand.ExecuteAsync(null);

        Assert.AreEqual("Reload", vm.LoadButtonLabel);
        await vm.LoadCommand.ExecuteAsync(null);

        Assert.AreEqual(2, saves.Loads);
        Assert.AreEqual(2, remembered);
        Assert.IsTrue(vm.HasSave);
        Assert.HasCount(1, vm.RecentSaves);
    }

    private static async Task WaitFor(Func<bool> condition)
    {
        for (var i = 0; i < 200 && !condition(); i++)
            await Task.Delay(10);
        Assert.IsTrue(condition());
    }

    internal sealed class CountingSaves : ISaveLoadService
    {
        public int Loads { get; private set; }

        public LoadedSave Load(string path)
        {
            Loads++;
            return new LoadedSave
            {
                WorldFolder = path,
                WorldName = "World",
                InGameDay = 12,
                Players = [],
                Guilds = [],
                Pals = [],
            };
        }
    }

    internal sealed class NoPicker : ISaveFilePicker
    {
        public Task<string?> PickSaveFileAsync() => Task.FromResult<string?>(null);
    }
}

[TestClass]
public class RememberedSettingsTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void SettingsChanges_AreWritten_AndComeBackInANewWindow()
    {
        var store = new InMemorySettingsStore();
        var first = NewWindow(store);

        first.LoadSave.GameSettings.BreedingTimeSecondsText = "45";
        first.LoadSave.GameSettings.MultipleBreedingFarms = !first.LoadSave.GameSettings.MultipleBreedingFarms;
        first.Solve.Settings.MaxBreedingStepsText = "8";
        first.Solve.Settings.MaxSolverIterationsText = "15";
        first.Solve.Settings.MaxWildPalsText = "2";
        first.Solve.Settings.AllowSpecialCakesForPassives = true;
        first.Solve.Settings.SolverIndex = SolverSettingsViewModel.CSharpSolverIndex; // RUST-SOLVER
        first.Solve.Surgery.UseGenderReversers = true;
        first.Solve.Surgery.SkipSurgerySearch = true;
        first.Solve.Surgery.MaxGoldCostText = "5000";
        var surgeryPassive = first.Solve.Surgery.Passives[0];
        var surgeryWas = surgeryPassive.IsAllowed;
        surgeryPassive.IsAllowed = !surgeryWas;
        first.Filters.Containers.Single(option => option.Key == "party").IsIncluded = false;
        var wild = first.Filters.WildPals.Pals[0];
        var wildWas = wild.IsAllowed;
        wild.IsAllowed = !wildWas;

        Assert.IsGreaterThan(0, store.SettingsWrites);

        var second = NewWindow(store);

        Assert.AreEqual("45", second.LoadSave.GameSettings.BreedingTimeSecondsText);
        Assert.AreEqual(first.LoadSave.GameSettings.MultipleBreedingFarms, second.LoadSave.GameSettings.MultipleBreedingFarms);
        Assert.AreEqual("8", second.Solve.Settings.MaxBreedingStepsText);
        Assert.AreEqual("15", second.Solve.Settings.MaxSolverIterationsText);
        Assert.AreEqual("2", second.Solve.Settings.MaxWildPalsText);
        Assert.IsTrue(second.Solve.Settings.AllowSpecialCakesForPassives);
        Assert.IsFalse(second.Solve.Settings.UseRustSolver); // RUST-SOLVER
        Assert.IsTrue(second.Solve.Surgery.UseGenderReversers);
        Assert.IsTrue(second.Solve.Surgery.SkipSurgerySearch);
        Assert.AreEqual("5000", second.Solve.Surgery.MaxGoldCostText);
        Assert.AreEqual(!surgeryWas, second.Solve.Surgery.Passives[0].IsAllowed);
        Assert.IsFalse(second.Filters.Containers.Single(option => option.Key == "party").IsIncluded);
        Assert.AreEqual(!wildWas, second.Filters.WildPals.Pals[0].IsAllowed);
    }

    [TestMethod]
    public void TargetPals_AreSaved_ButTheTargetTabStartsEmpty()
    {
        var store = new InMemorySettingsStore();
        var first = NewWindow(store);
        first.Target.SelectedSpecies = first.Target.AllSpecies.First(option => option.Pal.InternalName == "SheepBall");
        first.Target.MinHpText = "70";

        Assert.HasCount(1, store.Targets.Targets);
        Assert.AreEqual("SheepBall", store.Targets.Targets[0].Species);
        Assert.AreEqual(70, store.Targets.Targets[0].IvHp);

        var second = NewWindow(store);

        // The card is back in the dashboard's list…
        var card = second.TargetPals.Targets.Single();
        Assert.AreEqual("SheepBall", card.Snapshot.SpeciesInternalName);
        Assert.AreEqual(70, card.Snapshot.IvHp);
        // …but nothing is selected, so the shared editor (the Target tab) is empty.
        Assert.IsNull(second.TargetPals.SelectedTarget);
        Assert.IsFalse(second.Target.HasSpecies);
        Assert.AreEqual("", second.Target.MinHpText);

        // Clicking the card loads it, the same as during a session.
        second.TargetPals.Select(card);
        Assert.AreEqual("SheepBall", second.Target.SelectedSpecies?.Pal.InternalName);
        Assert.AreEqual("70", second.Target.MinHpText);
    }

    [TestMethod]
    public void CardAttacks_AreSaved_AndRestored()
    {
        var store = new InMemorySettingsStore();
        var first = NewWindow(store);
        first.Target.SelectedSpecies = first.Target.AllSpecies.First(option => option.Pal.InternalName == "SheepBall");
        var attack = first.Target.AllAttacks[0];
        first.Target.AttackSlots[0].Selected = attack;

        CollectionAssert.AreEqual(new[] { attack.Skill.InternalName }, store.Targets.Targets.Single().RequiredAttacks);

        var second = NewWindow(store);
        var card = second.TargetPals.Targets.Single();
        Assert.AreEqual(attack.Skill, card.Snapshot.RequiredAttacks.Single());
        StringAssert.Contains(card.PassivesSummary, "Attacks: " + attack.Name);

        second.TargetPals.Select(card);
        Assert.AreEqual(attack.Skill, second.Target.AttackSlots[0].Skill);
    }

    [TestMethod]
    public void DeletingACard_IsSaved()
    {
        var store = new InMemorySettingsStore();
        var first = NewWindow(store);
        first.Target.SelectedSpecies = first.Target.AllSpecies.First(option => option.Pal.InternalName == "SheepBall");
        Assert.HasCount(1, store.Targets.Targets);

        first.TargetPals.Delete(first.TargetPals.Targets.Single());

        Assert.IsEmpty(store.Targets.Targets);
        Assert.IsEmpty(NewWindow(store).TargetPals.Targets);
    }

    [TestMethod]
    public void UnknownSpecies_IsDropped_AndUnknownPassivesAreSkipped()
    {
        var passive = Db.PassiveSkills.First(skill => skill.IsStandardPassiveSkill);
        var store = new InMemorySettingsStore
        {
            Targets = new TargetPalsFile
            {
                Targets =
                [
                    new TargetPalRecord { Id = "gone", Species = "NoSuchPal" },
                    new TargetPalRecord { Id = "good", Species = "SheepBall", Gender = "nonsense", RequiredPassives = ["NoSuchPassive", passive.InternalName] },
                ],
            },
        };

        var window = NewWindow(store);

        var card = window.TargetPals.Targets.Single();
        Assert.AreEqual("good", card.Id);
        Assert.AreEqual(PalGender.WILDCARD, card.Snapshot.Gender);
        CollectionAssert.AreEqual(new[] { passive.InternalName }, card.Snapshot.RequiredPassiveInternalNames.ToArray());
    }

    [TestMethod]
    public async Task StartHereNextTime_LoadsTheLastSave_AndOpensTheDashboard()
    {
        var store = new InMemorySettingsStore();
        var first = NewWindow(store);
        first.LoadSave.SavePath = "/saves/world";
        await first.LoadSave.LoadCommand.ExecuteAsync(null);
        first.LoadSave.StartOnDashboard = true;
        Assert.IsTrue(store.Settings.StartOnDashboard);

        var second = NewWindow(store);
        Assert.IsTrue(second.LoadSave.StartOnDashboard);
        Assert.IsFalse(second.LoadSave.HasSave);

        await second.StartAsync();

        Assert.IsTrue(second.LoadSave.HasSave);
        Assert.AreEqual(MainWindowViewModel.BreedingTreeTab, second.SelectedTabIndex);
    }

    [TestMethod]
    public async Task WithoutStartHere_LaunchLoadsNothing()
    {
        var store = new InMemorySettingsStore();
        var first = NewWindow(store);
        first.LoadSave.SavePath = "/saves/world";
        await first.LoadSave.LoadCommand.ExecuteAsync(null);

        var second = NewWindow(store);
        await second.StartAsync();

        Assert.IsFalse(second.LoadSave.HasSave);
        Assert.AreEqual(MainWindowViewModel.LoadSaveTab, second.SelectedTabIndex);
    }

    [TestMethod]
    public async Task LoadingByHand_NeverChangesTabs_EvenWithStartHereChecked()
    {
        var window = NewWindow(new InMemorySettingsStore());
        window.LoadSave.StartOnDashboard = true;
        window.LoadSave.SavePath = "/saves/world";

        await window.LoadSave.LoadCommand.ExecuteAsync(null);

        Assert.IsTrue(window.LoadSave.HasSave);
        Assert.AreEqual(MainWindowViewModel.LoadSaveTab, window.SelectedTabIndex);
    }

    [TestMethod]
    public async Task ResetAllSettings_AfterConfirming_RestoresDefaults_AndKeepsTargetPals()
    {
        var store = new InMemorySettingsStore();
        var window = NewWindow(store, new GuildSaves());
        window.LoadSave.SavePath = "/saves/world";
        await window.LoadSave.LoadCommand.ExecuteAsync(null);
        window.SelectedTabIndex = MainWindowViewModel.BreedingTreeTab;
        Assert.IsTrue(window.ShowResetSettings);

        var lamball = window.Target.AllSpecies.First(option => option.Pal.InternalName == "SheepBall");
        window.Target.SelectedSpecies = lamball;
        var card = window.TargetPals.SelectedTarget!;
        var session = card.Session;

        var defaults = NewWindow(new InMemorySettingsStore());
        window.LoadSave.GameSettings.BreedingTimeSecondsText = "45";
        window.Solve.Settings.MaxWildPalsText = "4";
        window.Solve.Settings.AllowSpecialCakesForPassives = true;
        window.Solve.Settings.SolverIndex = SolverSettingsViewModel.CSharpSolverIndex; // RUST-SOLVER
        window.Solve.Surgery.UseGenderReversers = true;
        window.Solve.Surgery.MaxGoldCostText = "900";
        window.Solve.Surgery.Passives[0].IsAllowed = !window.Solve.Surgery.Passives[0].IsAllowed;
        window.Filters.Containers.Single(option => option.Key == "party").IsIncluded = false;
        window.Filters.WildPals.Pals[0].IsAllowed = !window.Filters.WildPals.Pals[0].IsAllowed;
        window.Filters.Guilds.Single(guild => guild.GuildId == "g1").IsChecked = true;
        window.LoadSave.StartOnDashboard = true;

        var asked = 0;
        window.ConfirmResetAsync = () =>
        {
            asked++;
            return Task.FromResult(true);
        };
        await window.ResetAllSettingsCommand.ExecuteAsync(null);

        Assert.AreEqual(1, asked);
        Assert.AreEqual(defaults.LoadSave.GameSettings.BreedingTimeSecondsText, window.LoadSave.GameSettings.BreedingTimeSecondsText);
        Assert.AreEqual(defaults.Solve.Settings.MaxWildPalsText, window.Solve.Settings.MaxWildPalsText);
        Assert.IsFalse(window.Solve.Settings.AllowSpecialCakesForPassives);
        Assert.IsTrue(window.Solve.Settings.UseRustSolver); // RUST-SOLVER
        Assert.IsFalse(window.Solve.Surgery.UseGenderReversers);
        Assert.AreEqual("0", window.Solve.Surgery.MaxGoldCostText);
        Assert.AreEqual(defaults.Solve.Surgery.Passives[0].IsAllowed, window.Solve.Surgery.Passives[0].IsAllowed);
        Assert.IsTrue(window.Filters.Containers.Single(option => option.Key == "party").IsIncluded);
        Assert.AreEqual(defaults.Filters.WildPals.Pals[0].IsAllowed, window.Filters.WildPals.Pals[0].IsAllowed);
        Assert.IsFalse(window.Filters.Guilds.SelectMany(guild => guild.Players).Any(player => player.IsChecked));
        Assert.IsFalse(window.LoadSave.StartOnDashboard);

        // Kept: the save, the Target Pals card, its solve, and the editor.
        Assert.IsTrue(window.LoadSave.HasSave);
        Assert.AreSame(card, window.TargetPals.Targets.Single());
        Assert.AreSame(card, window.TargetPals.SelectedTarget);
        Assert.AreSame(session, card.Session);
        Assert.AreEqual(lamball, window.Target.SelectedSpecies);
        Assert.HasCount(1, store.Targets.Targets);

        // The file now holds the defaults too, so they survive a restart.
        var restarted = NewWindow(store);
        Assert.AreEqual(defaults.Solve.Settings.MaxWildPalsText, restarted.Solve.Settings.MaxWildPalsText);
        Assert.IsFalse(restarted.LoadSave.StartOnDashboard);
    }

    [TestMethod]
    public async Task ResetAllSettings_DoesNothing_WhenTheUserCancels()
    {
        var window = NewWindow(new InMemorySettingsStore());
        window.Solve.Settings.MaxWildPalsText = "4";
        window.ConfirmResetAsync = () => Task.FromResult(false);

        await window.ResetAllSettingsCommand.ExecuteAsync(null);

        Assert.AreEqual("4", window.Solve.Settings.MaxWildPalsText);
    }

    [TestMethod]
    public async Task ResetAllSettings_DoesNothing_WithoutAConfirmation()
    {
        var window = NewWindow(new InMemorySettingsStore());
        window.Solve.Settings.MaxWildPalsText = "4";

        await window.ResetAllSettingsCommand.ExecuteAsync(null);

        Assert.AreEqual("4", window.Solve.Settings.MaxWildPalsText);
    }

    [TestMethod]
    public void ResetButton_OnlyShowsOnTheDashboard()
    {
        var window = NewWindow(new InMemorySettingsStore());

        Assert.IsFalse(window.ShowResetSettings);
    }

    [TestMethod]
    public void Restore_DoesNotWriteBackWhatItJustRead()
    {
        var store = new InMemorySettingsStore
        {
            Settings = new PortableSettings { Solver = new SolverSettingsState { MaxBreedingSteps = "7" } },
        };

        _ = NewWindow(store);

        Assert.AreEqual(0, store.SettingsWrites);
        Assert.AreEqual(0, store.TargetWrites);
    }

    [TestMethod]
    public void AStoreNotice_IsShownOnLoadSave()
    {
        var store = new InMemorySettingsStore { Notice = "Settings can't be saved here." };

        var window = NewWindow(store);

        Assert.IsTrue(window.LoadSave.HasSettingsNotice);
        Assert.AreEqual("Settings can't be saved here.", window.LoadSave.SettingsNotice);
    }

    [TestMethod]
    public async Task CheckedPlayers_SurviveAReload_AndARestart()
    {
        var store = new InMemorySettingsStore();
        var saves = new GuildSaves();
        var first = NewWindow(store, saves);
        first.LoadSave.SavePath = "/saves/world";
        await first.LoadSave.LoadCommand.ExecuteAsync(null);
        first.Filters.Guilds.Single(guild => guild.GuildId == "g1").IsChecked = true;

        await first.LoadSave.LoadCommand.ExecuteAsync(null);

        var afterReload = first.Filters.Guilds.SelectMany(guild => guild.Players).Where(player => player.IsChecked).Select(player => player.PlayerId);
        CollectionAssert.AreEqual(new[] { "p1" }, afterReload.ToArray());

        var second = NewWindow(store, saves);
        Assert.AreEqual("/saves/world", second.LoadSave.SavePath);
        await second.LoadSave.LoadCommand.ExecuteAsync(null);

        var afterRestart = second.Filters.Guilds.SelectMany(guild => guild.Players).Where(player => player.IsChecked).Select(player => player.PlayerId);
        CollectionAssert.AreEqual(new[] { "p1" }, afterRestart.ToArray());
    }

    internal static MainWindowViewModel NewWindowForTests(InMemorySettingsStore store) => NewWindow(store);

    private static MainWindowViewModel NewWindow(InMemorySettingsStore store, ISaveLoadService? saves = null)
    {
        var load = new LoadSaveViewModel(saves ?? new LoadSaveRememberedTests.CountingSaves(), new LoadSaveRememberedTests.NoPicker());
        var filters = new FiltersViewModel(load, Db);
        load.AttachFilters(filters);
        var target = new TargetSelectionViewModel(Db);
        var settings = new SolverSettingsViewModel();
        var solve = new SolverResultsViewModel(load, target, Db, filters: filters, settings: settings);
        var window = new MainWindowViewModel(load, target, solve, Db, filters);
        new RememberedSettings(window, store, Db, TimeSpan.Zero).Restore();
        return window;
    }

    private sealed class GuildSaves : ISaveLoadService
    {
        public LoadedSave Load(string path) => new()
        {
            WorldFolder = "/saves/world",
            WorldName = "Shared",
            Players =
            [
                new PlayerInstance { Name = "Alex", PlayerId = "p1" },
                new PlayerInstance { Name = "Blake", PlayerId = "p2" },
            ],
            Guilds =
            [
                new GuildInstance { Name = "Camp", Id = "g1", InternalName = "Camp", MemberIds = ["p1"] },
                new GuildInstance { Name = "Other", Id = "g2", InternalName = "Other", MemberIds = ["p2"] },
            ],
            Pals = [],
        };
    }
}
