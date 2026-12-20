// RUST-SOLVER: this whole file. It tests the Solver choice and the fall back to the C#
// solver. Delete it with rust-solver/ (see rust-solver/README.md).
using PalCalc.Model;
using PalCalc.Solver;
using PalCalc.Solver.Processing;
using PalCalc.UI.Avalonia.Services;
using PalCalc.UI.Avalonia.ViewModels;

namespace PalCalc.UI.Avalonia.Tests;

[TestClass]
public class SolverChoiceTests
{
    private static readonly PalDB Db = PalDB.LoadEmbedded();

    [TestMethod]
    public void NewSettings_UseTheRustSolver()
    {
        var settings = new SolverSettingsViewModel();

        Assert.AreEqual(SolverSettingsViewModel.RustSolverIndex, settings.SolverIndex);
        Assert.IsTrue(settings.UseRustSolver);
        Assert.HasCount(2, settings.SolverChoices);
    }

    [TestMethod]
    public void PickingCSharp_ChangesTheStamp_AndAClearedDropdownMeansRust()
    {
        var settings = new SolverSettingsViewModel();
        var rustStamp = settings.Stamp();

        settings.SolverIndex = SolverSettingsViewModel.CSharpSolverIndex;
        Assert.IsFalse(settings.UseRustSolver);
        Assert.AreNotEqual(rustStamp, settings.Stamp());

        settings.SolverIndex = -1;
        Assert.AreEqual(SolverSettingsViewModel.RustSolverIndex, settings.SolverIndex);
    }

    [TestMethod]
    [DataRow("CSharp", false)]
    [DataRow("csharp", false)]
    [DataRow("Rust", true)]
    [DataRow("something else", true)]
    [DataRow(null, true)]
    public void SavedSolver_IsRestored(string? saved, bool useRust)
    {
        var store = new InMemorySettingsStore
        {
            Settings = new PortableSettings { Solver = new SolverSettingsState { Solver = saved } },
        };

        var window = RememberedSettingsTests.NewWindowForTests(store);

        Assert.AreEqual(useRust, window.Solve.Settings.UseRustSolver);
    }

    [TestMethod]
    public void ChangingTheSolver_IsWritten()
    {
        var store = new InMemorySettingsStore();
        var window = RememberedSettingsTests.NewWindowForTests(store);

        window.Solve.Settings.SolverIndex = SolverSettingsViewModel.CSharpSolverIndex;

        Assert.AreEqual("CSharp", store.Settings.Solver?.Solver);
    }

    [TestMethod]
    public void CSharpPicked_RunsOnlyTheCSharpSolver()
    {
        var rust = new FakeEngine();
        var csharp = new FakeEngine();
        var engine = new SelectableSolverEngine(() => false, rust, csharp, () => null);

        var result = engine.Solve(Request(), new SolverStateController(), _ => { });

        Assert.AreEqual(0, rust.Calls);
        Assert.AreEqual(1, csharp.Calls);
        Assert.IsNull(result.Notice);
    }

    [TestMethod]
    public void RustPicked_RunsOnlyTheRustSolver()
    {
        var rust = new FakeEngine();
        var csharp = new FakeEngine();
        var engine = new SelectableSolverEngine(() => true, rust, csharp, () => null);

        var result = engine.Solve(Request(), new SolverStateController(), _ => { });

        Assert.AreEqual(1, rust.Calls);
        Assert.AreEqual(0, csharp.Calls);
        Assert.IsNull(result.Notice);
    }

    [TestMethod]
    public void RustMissing_RunsCSharp_AndSaysSo()
    {
        var rust = new FakeEngine();
        var csharp = new FakeEngine();
        var engine = new SelectableSolverEngine(() => true, rust, csharp, () => "not found");

        var result = engine.Solve(Request(), new SolverStateController(), _ => { });

        Assert.AreEqual(0, rust.Calls);
        Assert.AreEqual(1, csharp.Calls);
        Assert.AreEqual(SelectableSolverEngine.UnavailableNotice, result.Notice);
    }

    [TestMethod]
    public void RustError_RunsTheSearchAgainInCSharp_AndSaysSo()
    {
        var rust = new FakeEngine { Error = new InvalidOperationException("boom") };
        var csharp = new FakeEngine();
        var engine = new SelectableSolverEngine(() => true, rust, csharp, () => null);

        var result = engine.Solve(Request(), new SolverStateController(), _ => { });

        Assert.AreEqual(1, rust.Calls);
        Assert.AreEqual(1, csharp.Calls);
        Assert.AreEqual(SelectableSolverEngine.FailedNotice, result.Notice);
        Assert.IsFalse(result.IsCanceled);
    }

    [TestMethod]
    public void RustError_AfterCancel_DoesNotStartCSharp()
    {
        using var cts = new CancellationTokenSource();
        cts.Cancel();
        var rust = new FakeEngine { Error = new InvalidOperationException("boom") };
        var csharp = new FakeEngine();
        var engine = new SelectableSolverEngine(() => true, rust, csharp, () => null);

        var result = engine.Solve(Request(), new SolverStateController(cts.Token), _ => { });

        Assert.AreEqual(0, csharp.Calls);
        Assert.IsTrue(result.IsCanceled);
    }

    [TestMethod]
    public void Cancel_FromRust_IsNotTreatedAsAnError()
    {
        var rust = new FakeEngine { Error = new OperationCanceledException() };
        var csharp = new FakeEngine();
        var engine = new SelectableSolverEngine(() => true, rust, csharp, () => null);

        Assert.ThrowsExactly<OperationCanceledException>(() => engine.Solve(Request(), new SolverStateController(), _ => { }));
        Assert.AreEqual(0, csharp.Calls);
    }

    private static BreedingSolverRequest Request()
    {
        var limits = new SolverSearchLimits(1, 0, 1, TimeSpan.FromDays(1));
        var settings = SolverSettingsFactory.Create(Db, [], limits, new GameSettings(), new SurgerySearchOptions(false, 0, false, []));
        return new BreedingSolverRequest(new PalSpecifier { Pal = Db.Pals.First() }, settings);
    }

    private sealed class FakeEngine : IBreedingSolverEngine
    {
        public int Calls { get; private set; }

        public Exception? Error { get; init; }

        public string? Notice { get; init; }

        public SolverRunResult Solve(BreedingSolverRequest request, SolverStateController controller, Action<SolverStatus> onStatus)
        {
            Calls++;
            if (Error is not null)
                throw Error;
            return new SolverRunResult { Results = [], IsCanceled = false, Notice = Notice };
        }
    }
}
